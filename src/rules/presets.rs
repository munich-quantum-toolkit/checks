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

use super::{Analysis, Check, Fix, Rule, docs::commands};
use crate::diagnostic::{Finding, Source};
use anyhow::{Context, Result};
use serde::Deserialize;

pub const PATH: &str = "CMakePresets.json";

pub const DOCUMENTED: Rule = Rule {
    code: "CMAKE103",
    name: "unknown-documented-preset",
    explanation: include_str!("../../docs/rules/CMAKE103.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::ProjectDocs {
        metadata: PATH,
        run: check,
    },
};

#[derive(Deserialize)]
struct Preset {
    name: String,
    #[serde(default)]
    hidden: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Presets {
    configure_presets: Names,
    build_presets: Names,
    test_presets: Names,
    include: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(transparent)]
pub struct Names(Vec<Preset>);

impl Names {
    pub fn has(&self, name: &str) -> bool {
        self.0.iter().any(|p| !p.hidden && p.name == name)
    }

    fn spelling(&self, name: &str) -> Option<&str> {
        let mut choices = self
            .0
            .iter()
            .filter(|p| !p.hidden && p.name.eq_ignore_ascii_case(name));
        let candidate = choices.next()?;
        choices.next().is_none().then_some(candidate.name.as_str())
    }
}

impl Presets {
    pub fn includes_files(&self) -> bool {
        !self.include.is_empty()
    }

    pub fn stages(&self) -> [(&'static str, &Names); 3] {
        [
            ("configure", &self.configure_presets),
            ("build", &self.build_presets),
            ("test", &self.test_presets),
        ]
    }

    pub fn spelling(&self, name: &str) -> Option<String> {
        let candidate = self.configure_presets.spelling(name)?;
        (candidate == self.build_presets.spelling(name)?
            && candidate == self.test_presets.spelling(name)?)
        .then(|| candidate.to_owned())
    }
}

impl Analysis<'_> {
    pub fn presets(&self) -> Result<&Presets> {
        if let Some(file) = self.presets.get() {
            return Ok(file);
        }
        let presets = self
            .files
            .get(PATH)
            .map(|s| serde_json::from_str(s).context(PATH))
            .transpose()?
            .unwrap_or_default();
        Ok(self.presets.get_or_init(|| presets))
    }
}

fn command<'a, 'b>(
    line: &'a str,
    presets: &'b Presets,
) -> Option<(&'static str, &'b Names, &'a str)> {
    let [configure, build, test] = presets.stages();
    let line = line.trim_start();
    let mut args = line
        .strip_prefix("$ ")
        .unwrap_or(line)
        .split_ascii_whitespace();
    let ((stage, entries), flag) = match (args.next()?, args.next()?) {
        ("cmake", "--build") => (build, args.next()?),
        ("cmake", flag) => (configure, flag),
        ("ctest", flag) => (test, flag),
        _ => return None,
    };
    let raw = if flag == "--preset" {
        args.next()?
    } else {
        flag.strip_prefix("--preset=")?
    };
    let name = match raw.chars().next()? {
        q @ ('\'' | '"') => raw.strip_prefix(q)?.strip_suffix(q)?,
        _ => raw,
    };
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        || args.any(|word| word.starts_with("-S") || word.starts_with("--test-dir"))
    {
        return None;
    }
    Some((stage, entries, name))
}

fn check(path: &str, source: &str, inputs: &Analysis) -> Result<Vec<Finding>> {
    if !source.contains("--preset") {
        return Ok(vec![]);
    }
    let file = Source::new(path, source);
    let presets = inputs.presets()?;
    if presets.includes_files() {
        return Ok(vec![]);
    }
    let mut findings = Vec::new();
    for (stage, entries, name) in commands(source).filter_map(|line| command(line, presets)) {
        if !entries.has(name) {
            findings.push(Finding {
                code: DOCUMENTED.code,
                severity: Default::default(),
                primary: file.span(source.substr_range(name).unwrap().into()),
                related: None,
                message: format!("Unknown CMake {stage} preset `{name}`"),
                help: format!("Use a visible {stage} preset declared in `{PATH}`"),
                replacement: entries.spelling(name).map(str::to_owned),
            });
        }
    }
    Ok(findings)
}
