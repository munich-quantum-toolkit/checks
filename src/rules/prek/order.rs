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

use super::{Analysis, Check, Finding, Fix, HOOK_CONFIGS, Hook, Rule, Severity, Span};
use crate::rules::{
    Project,
    ci::yaml_range,
    lint::{self, RUFF_CONFIGS},
    package::PATH,
};
use anyhow::Result;
use std::ops::Range;

pub const RUFF: Rule = Rule {
    code: "PREK103",
    name: "ruff-hook-order",
    explanation: include_str!("../../../docs/rules/PREK103.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Configured {
        primary: &HOOK_CONFIGS,
        configs: RUFF_CONFIGS,
        run: order,
    },
};

fn fixes(inputs: &Analysis, hook: &Hook) -> Result<bool> {
    let has = |flags: &[&str]| hook.args.iter().any(|arg| flags.contains(&arg.as_str()));
    if has(&["--no-fix", "--no-fix-only", "--diff"]) {
        return Ok(false);
    }
    if has(&["--fix", "--fix-only"]) {
        return Ok(true);
    }
    if hook
        .args
        .iter()
        .any(|a| a == "--isolated" || a.starts_with("--config"))
    {
        return Ok(false);
    }
    let Some(&path) = RUFF_CONFIGS.iter().find(|p| inputs.files.contains_key(**p)) else {
        return Ok(false);
    };
    let project = if path == PATH {
        inputs.project()?
    } else {
        &Project::parse(&inputs.files[path])?
    };
    let Some(ruff) = lint::config(project, path, "ruff") else {
        return Ok(false);
    };
    Ok(["fix", "fix-only"]
        .iter()
        .any(|key| ruff.get(key).and_then(|v| v.as_bool()) == Some(true)))
}

fn priority(hook: &Hook) -> Option<u64> {
    hook.priority.as_ref()?.value.as_u64()
}

fn order(inputs: &Analysis) -> Result<Vec<Finding>> {
    let Some(path) = inputs.hook_config() else {
        return Ok(vec![]);
    };
    let source = &inputs.files[path];
    const REPO: &str = "https://github.com/astral-sh/ruff-pre-commit";
    if !source.contains(REPO) {
        return Ok(vec![]);
    }
    let mut findings = Vec::new();
    let hooks = inputs.hooks()?;
    for (i, repo) in hooks.repos.iter().enumerate() {
        if repo.repo.as_deref() != Some(REPO) {
            continue;
        }
        let unique = |name: &str| {
            let mut candidates = repo
                .hooks
                .iter()
                .enumerate()
                .filter(|(_, hook)| hook.id.value == name);
            let one = candidates.next()?;
            candidates.next().is_none().then_some(one)
        };
        let (Some((ci, check)), Some((fi, format))) = (unique("ruff-check"), unique("ruff-format"))
        else {
            continue;
        };
        let (Some(a), Some(b)) = (priority(check), priority(format)) else {
            continue;
        };
        if a < b
            || [check, format]
                .iter()
                .any(|h| h.files.is_some() || h.exclude.is_some())
            || !["pre-commit", "manual"]
                .iter()
                .any(|stage| check.runs_at(stage) && format.runs_at(stage))
            || !["python", "pyi"]
                .iter()
                .any(|tag| check.accepts(tag) && format.accepts(tag))
            || format
                .args
                .iter()
                .any(|arg| matches!(arg.as_str(), "--check" | "--diff"))
            || !fixes(inputs, check)?
        {
            continue;
        }
        let toml = path
            .ends_with(".toml")
            .then(|| toml_edit::Document::parse(source))
            .transpose()?;
        let range = |hook: &Hook, index| -> Option<Range<usize>> {
            if let Some(doc) = &toml {
                let root = if path == PATH {
                    doc.get("tool")?.get("prek")?
                } else {
                    doc.as_item()
                };
                root.get("repos")?
                    .get(i)?
                    .get("hooks")?
                    .get(index)?
                    .get("priority")?
                    .span()
            } else {
                yaml_range(hook.priority.as_ref()?, source).ok()
            }
        };
        let (Some(mut first), Some(mut last)) = (range(check, ci), range(format, fi)) else {
            continue;
        };
        if last.start < first.start {
            std::mem::swap(&mut first, &mut last);
        }
        let (primary, related, replacement) = if a != b
            && !hooks.has_anchors
            && first.end <= last.start
            && [first.clone(), last.clone()]
                .iter()
                .all(|r| source[r.clone()].bytes().all(|b| b.is_ascii_digit()))
        {
            let edit = format!(
                "{}{}{}",
                &source[last.clone()],
                &source[first.end..last.start],
                &source[first.clone()]
            );
            (first.start..last.end, None, Some(edit))
        } else {
            (first, Some(Span::new(path, source, last)), None)
        };
        findings.push(Finding {
            code: RUFF.code,
            severity: Severity::Warning,
            primary: Span::new(path, source, primary),
            related,
            message: "Ruff fixes may run during or after formatting".into(),
            help: "Give `ruff-check` a lower priority number than `ruff-format`".into(),
            replacement,
        });
    }
    Ok(findings)
}
