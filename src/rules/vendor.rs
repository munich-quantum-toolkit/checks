// Copyright (c) 2026 Munich Quantum Software Company GmbH
// All rights reserved.
//
// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use super::{Check, Fix, Rule};
use crate::{
    Sources,
    config::Settings,
    diagnostic::{Finding, Span},
    discovery::discover,
    relative,
};
use anyhow::{Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const VERSION: Rule = Rule {
    code: "VENDOR101",
    name: "snapshot-version",
    default: false,
    fix: Fix::None,
    explanation: include_str!("../../docs/rules/VENDOR101.md"),
    check: Check::Snapshot {
        contents: false,
        run: version,
    },
};

pub const MEMBERS: Rule = Rule {
    code: "VENDOR102",
    name: "snapshot-files",
    default: false,
    fix: Fix::None,
    explanation: include_str!("../../docs/rules/VENDOR102.md"),
    check: Check::Snapshot {
        contents: true,
        run: members,
    },
};

pub const HASHES: Rule = Rule {
    code: "VENDOR103",
    name: "snapshot-digest",
    default: false,
    fix: Fix::None,
    explanation: include_str!("../../docs/rules/VENDOR103.md"),
    check: Check::Snapshot {
        contents: true,
        run: hashes,
    },
};

fn member(name: &str) -> bool {
    name == "LICENSE"
        || (name.starts_with("include/")
            && matches!(
                name.rsplit_once('.').map(|(_, ext)| ext),
                Some("h" | "hpp" | "hh" | "hxx" | "cuh" | "inc")
            ))
}

// Discover inputs from the checkout. Never read a path supplied by a manifest.
pub(crate) fn plan(
    settings: &Settings,
    requested: &BTreeSet<String>,
    all: bool,
    tasks: &mut BTreeMap<String, Vec<&'static Rule>>,
) -> Result<()> {
    let vendor = Path::new("vendor");
    let touched = |dir: &Path| {
        all || requested
            .iter()
            .any(|p| dir.starts_with(p) || Path::new(p).starts_with(dir))
    };
    if !touched(vendor) {
        return Ok(());
    }
    let rules: Vec<_> = settings
        .rules
        .iter()
        .filter_map(|&rule| match rule.check {
            Check::Snapshot { contents, .. } => Some((rule, contents)),
            _ => None,
        })
        .collect();
    if rules.is_empty() || !vendor.is_dir() || vendor.is_symlink() {
        return Ok(());
    }
    let manifests = ignore::WalkBuilder::new(vendor)
        .max_depth(Some(3))
        .git_global(false)
        .build();
    for entry in manifests {
        let entry = entry?;
        if entry.depth() != 3
            || entry.file_name() != "PROVENANCE.json"
            || !entry.file_type().is_some_and(|kind| kind.is_file())
        {
            continue;
        }
        let root = entry.path().parent().unwrap();
        let version = root.file_name().unwrap().as_encoded_bytes();
        if !touched(root) || !version[0].is_ascii_digit() {
            continue;
        }
        let path = relative(entry.path())?;
        let active = rules
            .iter()
            .copied()
            .filter(|(r, _)| settings.allows(r, &path));
        let mut members = Vec::new();
        for (rule, contents) in active {
            tasks.entry(path.clone()).or_default().push(rule);
            if contents {
                members.push(rule);
            }
        }
        if members.is_empty() {
            continue;
        }
        discover(root, vec![root.to_owned()], |file| {
            let path = relative(file)?;
            if member(&relative(file.strip_prefix(root)?)?)
                && members.iter().any(|rule| settings.allows(rule, &path))
            {
                tasks.entry(path).or_default();
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct Manifest<'a> {
    embedded_version: &'a str,
    #[serde(default)]
    files: BTreeMap<String, &'a str>,
}

pub struct Snapshot<'a> {
    path: &'a str,
    root: &'a str,
    source: &'a str,
    manifest: Manifest<'a>,
    files: &'a Sources,
    settings: &'a Settings,
}

impl<'a> Snapshot<'a> {
    pub(crate) fn parse(path: &'a str, files: &'a Sources, settings: &'a Settings) -> Result<Self> {
        let source = &files[path];
        Ok(Self {
            path,
            root: path.strip_suffix("PROVENANCE.json").unwrap(),
            source,
            manifest: serde_json::from_str(source).with_context(|| path.to_owned())?,
            files,
            settings,
        })
    }

    fn recorded(&self, rule: &Rule) -> impl Iterator<Item = (&str, &str, Option<&str>)> {
        self.manifest.files.iter().filter_map(move |(name, &hash)| {
            let path = format!("{}{name}", self.root);
            let input = self.files.get(&path).map(String::as_str);
            (member(name) && self.settings.allows(rule, &path)).then_some((
                name.as_str(),
                hash,
                input,
            ))
        })
    }

    fn finding(&self, rule: &Rule, token: &str, message: String) -> Finding {
        let range = self
            .source
            .substr_range(token)
            .map_or(0..1, |r| r.start..r.end);
        Finding {
            code: rule.code,
            primary: Span::new(self.path, self.source, range),
            related: None,
            message,
            help: "Check the upstream snapshot and rerun the project's adoption procedure".into(),
            severity: Default::default(),
            replacement: None,
        }
    }
}

fn version(snapshot: &Snapshot) -> Vec<Finding> {
    let actual = snapshot.manifest.embedded_version;
    let directory = snapshot.path.rsplit('/').nth(1).unwrap();
    if actual == directory {
        return vec![];
    }
    vec![snapshot.finding(
        &VERSION,
        actual,
        format!("Embedded version {actual} differs from directory {directory}"),
    )]
}

fn members(snapshot: &Snapshot) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (name, hash, input) in snapshot.recorded(&MEMBERS) {
        if input.is_none() {
            findings.push(snapshot.finding(
                &MEMBERS,
                hash,
                format!("Missing snapshot file {name}"),
            ));
        }
    }
    let key = snapshot
        .source
        .matches("\"files\"")
        .next()
        .unwrap_or(snapshot.manifest.embedded_version);
    let names = snapshot
        .files
        .keys()
        .filter_map(|path| path.strip_prefix(snapshot.root))
        .filter(|&name| member(name) && name != "LICENSE");
    for name in std::iter::once("LICENSE").chain(names) {
        if !snapshot.manifest.files.contains_key(name)
            && snapshot
                .settings
                .allows(&MEMBERS, &format!("{}{name}", snapshot.root))
        {
            findings.push(snapshot.finding(
                &MEMBERS,
                key,
                format!("Snapshot lacks a record for {name}"),
            ));
        }
    }
    findings
}

fn digest(source: &str) -> String {
    use std::fmt::Write;
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(source) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

fn hashes(snapshot: &Snapshot) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (name, expected, input) in snapshot.recorded(&HASHES) {
        let Some(source) = input else { continue };
        // Git may check out text files with CRLF on Windows.
        if expected.eq_ignore_ascii_case(&digest(source))
            || source.contains("\r\n")
                && expected.eq_ignore_ascii_case(&digest(&source.replace("\r\n", "\n")))
        {
            continue;
        }
        findings.push(snapshot.finding(
            &HASHES,
            expected,
            format!("SHA-256 differs from the recorded digest for {name}"),
        ));
    }
    findings
}
