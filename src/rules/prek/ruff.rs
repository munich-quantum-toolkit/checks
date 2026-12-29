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

use super::{Analysis, Check, Finding, Fix, HOOK_CONFIGS, Hook, Rule, Span, field_range};
use crate::rules::{lint::RUFF_CONFIGS, setting_line, version_triplet};
use anyhow::Result;
use std::ops::Range;

const REPO: &str = "https://github.com/astral-sh/ruff-pre-commit";
impl super::Repo {
    fn is_ruff(&self) -> bool {
        self.repo
            .as_deref()
            .is_some_and(|url| url.strip_suffix(".git").unwrap_or(url) == REPO)
    }
}

pub const ORDER: Rule = rule!(
    "PREK103",
    "ruff-hook-order",
    Fix::Migration,
    Check::Configured {
        primary: &HOOK_CONFIGS,
        configs: RUFF_CONFIGS,
        run: order,
    },
);

fn fixes(inputs: &Analysis, hook: &Hook) -> Result<bool> {
    let has = |flags: &[&str]| hook.args().any(|arg| flags.contains(&arg));
    if has(&["--no-fix", "--no-fix-only", "--diff"]) {
        return Ok(false);
    }
    if has(&["--fix", "--fix-only"]) {
        return Ok(true);
    }
    if hook
        .args()
        .any(|a| a == "--isolated" || a.starts_with("--config"))
    {
        return Ok(false);
    }
    let Some(&path) = RUFF_CONFIGS.iter().find(|p| inputs.files.contains_key(**p)) else {
        return Ok(false);
    };
    let Some(ruff) = inputs.toml(path)?.tool_config(path, "ruff") else {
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
    if !source.contains(REPO) {
        return Ok(vec![]);
    }
    let mut findings = Vec::new();
    let hooks = inputs.hooks()?;
    for (i, repo) in hooks.repos.iter().enumerate() {
        if !repo.is_ruff() {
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
            || !["pre-commit", "manual"].iter().any(|stage| {
                super::runs_at(&check.stages, stage) && super::runs_at(&format.stages, stage)
            })
            || !["python", "pyi"]
                .iter()
                .any(|tag| check.accepts(tag) && format.accepts(tag))
            || format.args().any(|arg| matches!(arg, "--check" | "--diff"))
            || !fixes(inputs, check)?
        {
            continue;
        }
        let repos = inputs.toml_repos(path)?;
        let range = |hook: &Hook, index| -> Option<Range<usize>> {
            let item = repos.and_then(|r| r.get(i)?.get("hooks")?.get(index));
            field_range(item, "priority", hook.priority.as_ref()?, source).ok()
        };
        let (Some(first), Some(last)) = (range(check, ci), range(format, fi)) else {
            continue;
        };
        let swap = a != b
            && !hooks.has_anchors
            && [first.clone(), last.clone()]
                .into_iter()
                .all(|r| !r.is_empty() && source[r].bytes().all(|b| b.is_ascii_digit()));
        // Keep edits local so removing an intervening default cannot invalidate the swap.
        for (name, primary, other) in [
            ("ruff-check", &first, &last),
            ("ruff-format", &last, &first),
        ] {
            findings.push(Finding {
                code: ORDER.code,
                severity: Default::default(),
                primary: Span::new(path, source, primary.clone()),
                related: Some(Span::new(path, source, other.clone())),
                message: format!(
                    "Priority of `{name}` lets Ruff fixes run during or after formatting"
                ),
                help: "Give `ruff-check` a lower priority number than `ruff-format`".into(),
                replacement: swap.then(|| source[other.clone()].to_owned()),
            });
            if !swap {
                break;
            }
        }
    }
    Ok(findings)
}

pub const DEFAULTS: Rule = rule!(
    "PREK112",
    "redundant-ruff-hook-option",
    Fix::Safe,
    Check::Configured {
        primary: &HOOK_CONFIGS,
        configs: &[],
        run: defaults,
    },
);

fn known_defaults(rev: &str) -> bool {
    let Some((0, minor, patch)) = rev.strip_prefix('v').and_then(version_triplet) else {
        return false;
    };
    matches!((minor, patch), (16, 5..=10) | (17, 0..=8)) && rev == format!("v0.{minor}.{patch}")
}

fn defaults(inputs: &Analysis) -> Result<Vec<Finding>> {
    let Some(path) = inputs.hook_config() else {
        return Ok(vec![]);
    };
    let source = &inputs.files[path];
    if !source.contains(REPO) {
        return Ok(vec![]);
    }
    let hooks = inputs.hooks()?;
    let repos = inputs.toml_repos(path)?;
    let mut findings = Vec::new();
    for (i, repo) in hooks.repos.iter().enumerate() {
        // Only remove settings for tags with a verified hook manifest.
        if !repo.is_ruff()
            || !repo
                .rev
                .as_ref()
                .and_then(|v| v.as_str())
                .is_some_and(known_defaults)
        {
            continue;
        }
        for (j, h) in repo.hooks.iter().enumerate() {
            let id = &h.id.value;
            let types: &[&str] = match id.as_str() {
                "ruff-check" | "ruff" => &["python", "pyi", "jupyter"],
                "ruff-format" => &["python", "pyi", "jupyter", "markdown"],
                _ => continue,
            };
            let item = repos.and_then(|r| r.get(i)?.get("hooks")?.get(j));
            let mut report = |key: &str, span: Range<usize>| {
                let line = setting_line(source, &span, key).filter(|_| !hooks.has_anchors);
                findings.push(Finding {
                    code: DEFAULTS.code,
                    severity: Default::default(),
                    message: format!("`{id}` already uses this `{key}` setting"),
                    replacement: line.as_ref().map(|_| String::new()),
                    primary: Span::new(path, source, line.unwrap_or(span)),
                    related: None,
                    help: format!("Remove `{key}` to inherit the hook default"),
                });
            };
            if let Some(flag) = &h.require_serial
                && flag.value
            {
                report(
                    "require_serial",
                    field_range(item, "require_serial", flag, source)?,
                );
            }
            if let Some(list) = &h.types_or
                && list.value.len() == types.len()
                && types.iter().all(|t| list.value.iter().any(|v| v == t))
            {
                let mut span = field_range(item, "types_or", list, source)?;
                // YAML reports only the opening bracket of a flow sequence.
                if &source[span.clone()] == "["
                    && let Some((items, _)) = source[span.end..].split_once(']')
                    && !items.contains(['\n', '#'])
                {
                    span.end += items.len() + 1;
                }
                report("types_or", span);
            }
        }
    }
    Ok(findings)
}
