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

fn conflict(inputs: &Analysis) -> Result<Vec<Finding>> {
    let Some(path) = inputs.hook_config() else {
        return Ok(vec![]);
    };
    let source = &inputs.files[path];
    let hooks = inputs.hooks()?;
    let repos = inputs.toml_repos(path)?;
    let mut candidate = None;
    let can_add = super::runs_at(&hooks.default_stages, "pre-commit");
    for (i, repo) in hooks.repos.iter().enumerate() {
        let url = repo.repo.as_deref().unwrap_or_default();
        if url != "builtin" && url.trim_end_matches(".git") != STANDARD {
            continue;
        }
        for (j, hook) in repo.hooks.iter().enumerate() {
            let item = repos.and_then(|r| r.get(i)?.get("hooks")?.get(j));
            if hook.id.value != ID {
                candidate.get_or_insert((hook, item, can_add));
                continue;
            }
            let active = hook.at_commit(&hooks.default_stages)
                && hook.entry.is_none()
                && hook.pass_filenames.as_ref().is_none_or(|v| v.value);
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
    }
    let Some((hook, item, editable)) = candidate else {
        return Ok(vec![]);
    };
    let range = hook_range(hook, item, source)?;
    let replacement = if editable && !hooks.has_anchors {
        edit(source, path, &range, hook, item)
    } else {
        None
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

fn hook_range(hook: &Hook, item: Option<&Item>, source: &str) -> Result<Range<usize>> {
    if let Some(item) = item {
        Ok(item.get("id").and_then(Item::span).unwrap_or_default())
    } else {
        yaml_range(&hook.id, source)
    }
}

fn edit(
    source: &str,
    path: &str,
    range: &Range<usize>,
    hook: &Hook,
    item: Option<&Item>,
) -> Option<String> {
    let id = &source[range.clone()];
    if unquote(id)? != hook.id.value {
        return None;
    }
    if let Some(item) = item {
        return (hook.id.value == ID && item.is_inline_table() && item.get("args").is_none())
            .then(|| format!("{id}, args = [\"{FLAG}\"]"));
    }
    let line = source[..range.start].rsplit('\n').next()?;
    let indent = line.strip_suffix("- id: ")?;
    let suffix = source[range.end..].split('\n').next()?;
    if !indent.trim().is_empty() || !suffix.trim().is_empty() {
        return None;
    }
    let nl = newline(source);
    let args = format!("{nl}{indent}  args: [{FLAG}]");
    if hook.id.value != ID {
        return Some(format!(
            "{ID}{args}{nl}{indent}  priority: 0{nl}{indent}- id: {id}"
        ));
    }
    // Do not insert a second args key next to an explicit empty list.
    let edit = format!("{id}{args}");
    let mut candidate = source.to_owned();
    candidate.replace_range(range.clone(), &edit);
    Hooks::parse(path, &candidate).ok()?;
    Some(edit)
}
