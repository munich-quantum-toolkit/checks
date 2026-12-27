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
    HOOK_CONFIGS, Sources,
    diagnostic::{Finding, Span},
};
use anyhow::{Context, Result};
use serde::Deserialize;
use serde_saphyr::Spanned;
use std::collections::BTreeMap;

pub const RULE: Rule = Rule {
    code: "CI101",
    name: "missing-ty-hook",
    explanation: include_str!("../../docs/rules/CI101.md"),
    default: false,
    fix: Fix::None,
    check: Check::Workflow(check),
};

const LINTER: &str =
    "munich-quantum-toolkit/workflows/.github/workflows/reusable-python-linter.yml@";

// These releases default enable-ty to true and run `uvx prek run -a ty`.
const REFS: &[&str] = &[
    "v3.1.0",
    "2e4d97630cc3499f7532fba756e8f13b6d2dae6d",
    "v3.1.1",
    "e83939ee416074b48eccb2022767de812c701465",
    "v3.1.2",
    "13350d1839a72acdcc87c1b12a9239faf5899b5d",
];

#[derive(Deserialize)]
struct Workflow {
    #[serde(default)]
    jobs: BTreeMap<String, Job>,
}

#[derive(Deserialize)]
struct Job {
    uses: Option<Spanned<String>>,
    #[serde(default)]
    with: Inputs,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Inputs {
    enable_ty: Option<String>,
}

#[derive(Deserialize)]
struct Config {
    repos: Vec<Repo>,
}

#[derive(Deserialize)]
struct Repo {
    hooks: Vec<Hook>,
}

#[derive(Deserialize)]
struct Hook {
    id: String,
    alias: Option<String>,
}

fn has_ty(path: &str, source: &str) -> Result<bool> {
    let config: Config = match path {
        "prek.toml" => toml::from_str(source)?,
        "pyproject.toml" => {
            let project: toml::Table = toml::from_str(source)?;
            let Some(prek) = project.get("tool").and_then(|tool| tool.get("prek")) else {
                return Ok(false);
            };
            prek.clone().try_into()?
        }
        _ => serde_saphyr::from_str(source)?,
    };
    Ok(config
        .repos
        .iter()
        .flat_map(|repo| &repo.hooks)
        .any(|hook| hook.id == "ty" || hook.alias.as_deref() == Some("ty")))
}

fn check(path: &str, files: &Sources, skipped: &mut Vec<String>) -> Result<Vec<Finding>> {
    let source = &files[path];
    if !source.contains(LINTER) {
        return Ok(vec![]);
    }
    let workflow: Workflow = serde_saphyr::from_str(source).with_context(|| path.to_owned())?;
    let mut calls = Vec::new();
    for (job, call) in workflow.jobs {
        let Some(uses) = call.uses else { continue };
        let Some(revision) = uses.value.strip_prefix(LINTER) else {
            continue;
        };
        match call.with.enable_ty.as_deref() {
            Some("false") => (),
            _ if !REFS.contains(&revision) => skipped.push(format!(
                "CI101 unknown linter revision `{revision}` at {path} (job {job})"
            )),
            None | Some("true") => calls.push((job, uses)),
            _ => skipped.push(format!("CI101 dynamic enable-ty at {path} (job {job})")),
        }
    }
    if calls.is_empty() {
        return Ok(vec![]);
    }
    let config = HOOK_CONFIGS
        .into_iter()
        .find(|name| files.contains_key(*name));
    if let Some(name) = config
        && has_ty(name, &files[name]).with_context(|| name)?
    {
        return Ok(vec![]);
    }
    let name = config.unwrap_or(".pre-commit-config.yaml");
    let mut findings = Vec::new();
    for (job, uses) in calls {
        let span = uses.referenced.span();
        let start = span.byte_offset().context("missing YAML byte offset")? as usize;
        let end = start + span.byte_len().context("missing YAML byte length")? as usize;
        let range = source
            .get(start..end)
            .context("invalid YAML span")?
            .find(&uses.value)
            .map_or(start..end, |i| start + i..start + i + uses.value.len());
        findings.push(Finding {
            code: RULE.code,
            severity: Default::default(),
            primary: Span::new(path, source, range),
            related: None,
            message: format!("Job `{job}` requests `ty` but no root hook has that ID or alias"),
            help: format!(
                "Configure the `ty` hook in {name} or set `enable-ty: false` for this job"
            ),
            replacement: None,
        });
    }
    Ok(findings)
}
