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

pub(super) mod order;
pub(super) mod ty;
pub(super) mod uv;

use super::{Analysis, Check, Fix, Rule, bind::STUBS};
use crate::{
    HOOK_CONFIGS,
    diagnostic::{Finding, Severity, Span},
};
use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Default, Deserialize)]
pub(super) struct Hooks {
    repos: Vec<Repo>,
    #[serde(skip)]
    has_anchors: bool,
}

#[derive(Deserialize)]
struct Repo {
    repo: Option<String>,
    rev: Option<serde_saphyr::Spanned<String>>,
    hooks: Vec<Hook>,
}

#[derive(Deserialize)]
struct Hook {
    id: serde_saphyr::Spanned<String>,
    alias: Option<String>,
    entry: Option<String>,
    language: Option<String>,
    priority: Option<serde_saphyr::Spanned<serde_json::Value>>,
    #[serde(default)]
    args: Vec<serde_saphyr::Spanned<String>>,
    pass_filenames: Option<serde_saphyr::Spanned<bool>>,
    files: Option<String>,
    exclude: Option<String>,
    #[serde(default)]
    types: Vec<String>,
    #[serde(default)]
    types_or: Vec<String>,
    #[serde(default)]
    exclude_types: Vec<String>,
    #[serde(default)]
    stages: Vec<String>,
    #[serde(default)]
    always_run: bool,
}

impl Hooks {
    fn parse(path: &str, source: &str) -> Result<Self> {
        Ok(match path {
            "prek.toml" => toml::from_str(source)?,
            "pyproject.toml" => {
                let project: toml::Table = toml::from_str(source)?;
                let Some(prek) = project.get("tool").and_then(|tool| tool.get("prek")) else {
                    return Ok(Self::default());
                };
                prek.clone().try_into()?
            }
            _ => {
                let (mut hooks, anchors) = super::ci::parse_yaml::<Self>(source)?;
                hooks.has_anchors = anchors;
                hooks
            }
        })
    }
}

impl Analysis<'_> {
    pub(super) fn hook_config(&self) -> Option<&'static str> {
        HOOK_CONFIGS
            .into_iter()
            .find(|name| self.files.contains_key(*name))
    }

    fn hooks(&self) -> Result<&Hooks> {
        let Some(path) = self.hook_config() else {
            return Ok(self.hooks.get_or_init(Hooks::default));
        };
        if let Some(hooks) = self.hooks.get() {
            return Ok(hooks);
        }
        let config = Hooks::parse(path, &self.files[path]).with_context(|| path)?;
        Ok(self.hooks.get_or_init(|| config))
    }

    fn matching_hooks<'a>(&'a self, selector: &'a str) -> Result<impl Iterator<Item = &'a Hook>> {
        Ok(self
            .hooks()?
            .repos
            .iter()
            .flat_map(|repo| &repo.hooks)
            .filter(move |hook| {
                hook.id.value == selector || hook.alias.as_deref() == Some(selector)
            }))
    }

    pub(super) fn has_hook(&self, selector: &str) -> Result<bool> {
        Ok(self.matching_hooks(selector)?.next().is_some())
    }
}

impl Hook {
    fn args(&self) -> impl Iterator<Item = &str> {
        self.args.iter().map(|arg| arg.value.as_str())
    }

    fn runs_at(&self, stage: &str) -> bool {
        self.stages.is_empty()
            || self
                .stages
                .iter()
                .any(|s| s == stage || (s == "commit" && stage == "pre-commit"))
    }

    fn accepts(&self, kind: &str) -> bool {
        let tag =
            |s: &String| s == kind || matches!(s.as_str(), "file" | "text" | "non-executable");
        self.always_run
            || (self.types.iter().all(tag)
                && (self.types_or.is_empty() || self.types_or.iter().any(tag))
                && !self.exclude_types.iter().any(tag))
    }
}

pub const MISSING: Rule = Rule {
    code: "PREK101",
    name: "missing-stub-hook",
    explanation: include_str!("../../docs/rules/PREK101.md"),
    default: false,
    fix: Fix::None,
    check: Check::Configured {
        primary: &["noxfile.py"],
        configs: &HOOK_CONFIGS,
        run: |inputs| check(inputs, &MISSING),
    },
};

pub const FILTERED: Rule = Rule {
    code: "PREK102",
    name: "filtered-stub-hook",
    explanation: include_str!("../../docs/rules/PREK102.md"),
    default: false,
    fix: Fix::None,
    check: Check::Configured {
        primary: &["noxfile.py"],
        configs: &HOOK_CONFIGS,
        run: |inputs| check(inputs, &FILTERED),
    },
};

fn check(inputs: &Analysis, rule: &Rule) -> Result<Vec<Finding>> {
    let Some(file) = inputs.nox()? else {
        return Ok(vec![]);
    };
    let Some(call) = file.calls(STUBS).next() else {
        return Ok(vec![]);
    };
    let mut findings = Vec::new();
    for selector in ["license-tools", "ruff-check", "ruff-format"] {
        let mut hooks = inputs.matching_hooks(selector)?.peekable();
        let first = hooks.peek().copied();
        let missing = first.is_none();
        if missing != (rule.code == MISSING.code)
            || hooks.any(|h| (h.runs_at("pre-commit") || h.runs_at("manual")) && h.accepts("pyi"))
        {
            continue;
        }
        let (message, help) = if missing {
            (
                format!("MQT Nox requests missing hook `{selector}`"),
                "Configure a hook with this ID or alias",
            )
        } else {
            (
                format!("Hook `{selector}` filters out generated stubs"),
                "Review its stages and file types for `.pyi` files",
            )
        };
        let hook = match (first, selector) {
            (None, "ruff-format") => inputs.matching_hooks("ruff-check")?.next(),
            (None, "ruff-check") => inputs.matching_hooks("ruff-format")?.next(),
            _ => first,
        };
        let path = inputs.hook_config().unwrap_or(".pre-commit-config.yaml");
        let related = hook.and_then(|h| super::ci::location(path, &inputs.files[path], &h.id).ok());
        findings.push(Finding {
            code: rule.code,
            severity: Severity::Warning,
            primary: Span::new(
                "noxfile.py",
                file.source,
                call.child_by_field_name("function").unwrap().byte_range(),
            ),
            related,
            message,
            help: format!("{help} in `{path}`"),
            replacement: None,
        });
    }
    Ok(findings)
}
