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

use super::{Analysis, Check, Finding, Fix, HOOK_CONFIGS, Hook, Hooks, Rule, Span};
use crate::rules::{ci::yaml_range, lint::newline, unquote};
use anyhow::Result;
use serde_saphyr::Spanned;
use std::ops::Range;
use toml_edit::Item;

pub const CONFLICT: Rule = rule!(
    "PREK110",
    "merge-conflict-markers",
    Fix::Migration,
    Check::Configured {
        primary: &HOOK_CONFIGS,
        configs: &[],
        run: conflict,
    },
);

const STANDARD: &str = "https://github.com/pre-commit/pre-commit-hooks";
const ID: &str = "check-merge-conflict";
const FLAG: &str = "--assume-in-merge";

pub const WHITESPACE: Rule = rule!(
    "PREK111",
    "stage-whitespace-fixes",
    Fix::Migration,
    Check::Configured {
        primary: &HOOK_CONFIGS,
        configs: &[],
        run: whitespace,
    },
);

fn standard<'a>(
    hooks: &'a Hooks,
    repos: Option<&'a Item>,
) -> impl Iterator<Item = (&'a Hook, Option<&'a Item>)> {
    hooks
        .repos
        .iter()
        .enumerate()
        .filter(|(_, repo)| {
            let url = repo.repo.as_deref().unwrap_or_default();
            url == "builtin" || url.trim_end_matches(".git") == STANDARD
        })
        .flat_map(move |(i, repo)| {
            let items = repos.and_then(|r| r.get(i)?.get("hooks"));
            repo.hooks
                .iter()
                .enumerate()
                .map(move |(j, hook)| (hook, items.and_then(|a| a.get(j))))
        })
}

fn active(hook: &Hook, hooks: &Hooks) -> bool {
    hook.at_commit(&hooks.default_stages)
        && hook.entry.is_none()
        && hook.pass_filenames.as_ref().is_none_or(|v| v.value)
}

fn whitespace(inputs: &Analysis) -> Result<Vec<Finding>> {
    let Some(path) = inputs.hook_config() else {
        return Ok(vec![]);
    };
    let source = &inputs.files[path];
    let hooks = inputs.hooks()?;
    let mut findings = Vec::new();
    for (hook, item) in standard(hooks, inputs.toml_repos(path)?) {
        let name = &hook.id.value;
        if !matches!(name.as_str(), "end-of-file-fixer" | "trailing-whitespace")
            || !active(hook, hooks)
            || hook.language.is_some()
            || hook.additional_dependencies.is_some()
            || hook.stage_fixed.as_ref().is_some_and(|v| v.value)
        {
            continue;
        }
        let (range, replacement) = if let Some(flag) = &hook.stage_fixed {
            let range = field_range(item, "stage_fixed", flag, source)?;
            let edit = source[range.clone()]
                .eq_ignore_ascii_case("false")
                .then(|| "true".into());
            (range, edit)
        } else {
            let range = field_range(item, "id", &hook.id, source)?;
            let edit = if unquote(&source[range.clone()]) == Some(&hook.id.value) {
                setting(path, source, &range, item, "stage_fixed", "true")
            } else {
                None
            };
            (range.end..range.end, edit)
        };
        findings.push(Finding {
            code: WHITESPACE.code,
            severity: Default::default(),
            primary: Span::new(path, source, range),
            related: None,
            message: format!("The `{name}` hook leaves whitespace fixes unstaged"),
            help: "Set `stage_fixed: true` to include whitespace fixes in the commit".into(),
            replacement: if hooks.has_anchors { None } else { replacement },
        });
    }
    Ok(findings)
}

fn conflict(inputs: &Analysis) -> Result<Vec<Finding>> {
    let Some(path) = inputs.hook_config() else {
        return Ok(vec![]);
    };
    let source = &inputs.files[path];
    let hooks = inputs.hooks()?;
    let repos = inputs.toml_repos(path)?;
    let mut candidate = None;
    let can_add = super::runs_at(&hooks.default_stages, "pre-commit");
    for (hook, item) in standard(hooks, repos) {
        if hook.id.value != ID {
            candidate.get_or_insert((hook, item, can_add));
            continue;
        }
        let active = active(hook, hooks);
        if active
            && hook
                .args()
                .take_while(|arg| *arg != "--")
                .any(|arg| arg == FLAG)
        {
            return Ok(vec![]);
        }
        candidate = Some((hook, item, active && hook.args.is_empty()));
    }
    let Some((hook, item, editable)) = candidate else {
        return Ok(vec![]);
    };
    let range = field_range(item, "id", &hook.id, source)?;
    let replacement = if !editable
        || hooks.has_anchors
        || (item.is_some() && hook.id.value != ID)
        || unquote(&source[range.clone()]) != Some(&hook.id.value)
    {
        None
    } else if hook.id.value != ID {
        insert_hook(source, &range)
    } else {
        let args = if item.is_some() {
            r#"["--assume-in-merge"]"#
        } else {
            "[--assume-in-merge]"
        };
        setting(path, source, &range, item, "args", args)
            .map(|extra| format!("{}{extra}", &source[range.clone()]))
    };
    Ok(vec![Finding {
        code: CONFLICT.code,
        severity: Default::default(),
        primary: Span::new(path, source, range),
        related: None,
        message: "Ordinary commits can skip the merge conflict check".into(),
        help: format!("Run `{ID}` with `{FLAG}` on staged files"),
        replacement,
    }])
}

fn field_range<T>(
    item: Option<&Item>,
    key: &str,
    value: &Spanned<T>,
    source: &str,
) -> Result<Range<usize>> {
    if let Some(item) = item {
        Ok(item.get(key).and_then(Item::span).unwrap_or_default())
    } else {
        yaml_range(value, source)
    }
}

fn indent<'a>(source: &'a str, range: &Range<usize>) -> Option<&'a str> {
    let line = source[..range.start].rsplit('\n').next()?;
    let indent = line.strip_suffix("- id: ")?;
    let suffix = source[range.end..].split('\n').next()?;
    (indent.trim().is_empty() && suffix.trim().is_empty()).then_some(indent)
}

fn insert_hook(source: &str, range: &Range<usize>) -> Option<String> {
    let id = &source[range.clone()];
    let indent = indent(source, range)?;
    let nl = newline(source);
    Some(format!(
        "{ID}{nl}{indent}  args: [{FLAG}]{nl}{indent}  priority: 0{nl}{indent}- id: {id}"
    ))
}

fn setting(
    path: &str,
    source: &str,
    range: &Range<usize>,
    item: Option<&Item>,
    key: &str,
    value: &str,
) -> Option<String> {
    if let Some(item) = item {
        return (item.is_inline_table() && item.get(key).is_none())
            .then(|| format!(", {key} = {value}"));
    }
    let indent = indent(source, range)?;
    let edit = format!("{}{indent}  {key}: {value}", newline(source));
    // Reject duplicate keys such as an explicitly empty args list.
    let mut candidate = source.to_owned();
    candidate.insert_str(range.end, &edit);
    Hooks::parse(path, &candidate).ok()?;
    Some(edit)
}
