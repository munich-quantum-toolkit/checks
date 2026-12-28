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

use super::{Analysis, Check, Finding, Fix, HOOK_CONFIGS, Rule, Span};
use crate::rules::{Project, ci::yaml_range, lint::config, package::PATH, selectors, unquote};
use anyhow::Result;

const REPO: &str = "https://github.com/astral-sh/ty-pre-commit";

impl super::Repo {
    pub(super) fn is_ty(&self) -> bool {
        self.repo
            .as_deref()
            .is_some_and(|url| url.trim_end_matches(".git") == REPO)
    }
}

pub const SELECTOR: Rule = Rule {
    code: "PREK105",
    name: "unknown-ty-selector",
    default: false,
    fix: Fix::Migration,
    explanation: include_str!("../../../docs/rules/PREK105.md"),
    check: Check::Configured {
        primary: &HOOK_CONFIGS,
        configs: &[PATH],
        run: |inputs| check(inputs, &SELECTOR),
    },
};

pub const FILENAMES: Rule = Rule {
    code: "PREK106",
    name: "ty-pass-filenames",
    default: false,
    fix: Fix::Migration,
    explanation: include_str!("../../../docs/rules/PREK106.md"),
    check: Check::Configured {
        primary: &HOOK_CONFIGS,
        configs: &[],
        run: |inputs| check(inputs, &FILENAMES),
    },
};

fn check(inputs: &Analysis, rule: &Rule) -> Result<Vec<Finding>> {
    let Some(path) = inputs.hook_config() else {
        return Ok(vec![]);
    };
    let source = &inputs.files[path];
    if !source.contains(REPO) || (rule.code == SELECTOR.code && !inputs.files.contains_key(PATH)) {
        return Ok(vec![]);
    }
    let hooks = inputs.hooks()?;
    let toml = path
        .ends_with(".toml")
        .then(|| Project::parse(source))
        .transpose()?;
    let mut findings = Vec::new();
    for (i, repo) in hooks.repos.iter().enumerate() {
        if !repo.is_ty() {
            continue;
        }
        for (j, hook) in repo.hooks.iter().enumerate() {
            if hook.id.value != "ty"
                || hook.entry.is_some()
                || !matches!(hook.language.as_deref(), None | Some("python"))
            {
                continue;
            }
            let item = toml.as_ref().and_then(|doc| {
                config(doc, path, "prek")?
                    .get("repos")?
                    .get(i)?
                    .get("hooks")?
                    .get(j)
            });
            if rule.code == FILENAMES.code {
                let Some(flag) = hook.pass_filenames.as_ref().filter(|v| v.value) else {
                    continue;
                };
                let bytes = if let Some(item) = item {
                    let Some(range) = item.get("pass_filenames").and_then(|v| v.span()) else {
                        continue;
                    };
                    range
                } else {
                    yaml_range(flag, source)?
                };
                findings.push(Finding {
                    code: rule.code,
                    severity: Default::default(),
                    primary: Span::new(path, source, bytes.clone()),
                    related: None,
                    message: "The ty hook passes filenames to `uv check`, which accepts no paths"
                        .into(),
                    help: "Set `pass_filenames` to false to check the whole project".into(),
                    replacement: (!hooks.has_anchors && source[bytes].eq_ignore_ascii_case("true"))
                        .then(|| "false".into()),
                });
                continue;
            }
            if hook.args.is_empty() {
                continue;
            }
            let args = hook
                .args
                .iter()
                .enumerate()
                .map(|(index, arg)| {
                    let range = if let Some(item) = item {
                        item.get("args")?.get(index)?.span()?
                    } else {
                        yaml_range(arg, source).ok()?
                    };
                    unquote(&source[range]).filter(|text| *text == arg.value)
                })
                .collect::<Option<Vec<_>>>();
            if let Some(args) = args {
                let mut found = selectors::check(rule, path, source, &args, inputs.project()?);
                if hooks.has_anchors {
                    for finding in &mut found {
                        finding.replacement = None;
                    }
                }
                findings.extend(found);
            }
        }
    }
    Ok(findings)
}
