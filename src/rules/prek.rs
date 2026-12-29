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

pub(super) mod minimum;
pub(super) mod project;
pub(super) mod ruff;
pub(super) mod rumdl;
pub(super) mod standard;
pub(super) mod ty;

use super::{Analysis, Check, Fix, Rule, bind::STUBS};
use crate::{
    HOOK_CONFIGS,
    diagnostic::{Source, Span, Violation},
};
use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::Value;
use serde_saphyr::Spanned;
use std::ops::Range;
use toml_edit::Item;

#[derive(Default, Deserialize)]
pub(super) struct Hooks {
    repos: Vec<Repo>,
    minimum_prek_version: Option<Spanned<Value>>,
    #[serde(default)]
    default_stages: Vec<String>,
    files: Option<Value>,
    exclude: Option<Value>,
    #[serde(skip)]
    has_anchors: bool,
}

#[derive(Deserialize)]
struct Repo {
    repo: Option<String>,
    rev: Option<Value>,
    hooks: Vec<Hook>,
}

impl Repo {
    fn is_remote(&self, repository: &str) -> bool {
        self.repo
            .as_deref()
            .is_some_and(|url| url.strip_suffix(".git").unwrap_or(url) == repository)
    }
}

#[derive(Deserialize)]
struct Hook {
    id: Spanned<String>,
    alias: Option<String>,
    entry: Option<String>,
    language: Option<String>,
    priority: Option<Spanned<Value>>,
    #[serde(default)]
    args: Vec<Spanned<String>>,
    pass_filenames: Option<Spanned<bool>>,
    stage_fixed: Option<Spanned<bool>>,
    require_serial: Option<Spanned<bool>>,
    files: Option<Value>,
    exclude: Option<Value>,
    additional_dependencies: Option<Vec<String>>,
    #[serde(default)]
    types: Vec<String>,
    types_or: Option<Spanned<Vec<String>>>,
    #[serde(default)]
    exclude_types: Vec<String>,
    #[serde(default)]
    stages: Vec<String>,
    #[serde(default)]
    always_run: bool,
}

fn hook_item(root: Option<&Item>, repo: usize, hook: usize) -> Option<&Item> {
    root?.get("repos")?.get(repo)?.get("hooks")?.get(hook)
}

impl Hooks {
    // Match each deserialized hook to the original TOML item in declaration order.
    fn entries<'a>(
        &'a self,
        root: Option<&'a Item>,
    ) -> impl Iterator<Item = (&'a Repo, &'a Hook, Option<&'a Item>)> {
        self.repos.iter().enumerate().flat_map(move |(i, repo)| {
            repo.hooks
                .iter()
                .enumerate()
                .map(move |(j, hook)| (repo, hook, hook_item(root, i, j)))
        })
    }

    fn parse(path: &str, source: &str) -> Result<Self> {
        Ok(match path {
            "prek.toml" => toml::from_str(source)?,
            "pyproject.toml" => match crate::config::tool_section(source, "prek")? {
                Some(section) => section.try_into()?,
                None => Self::default(),
            },
            _ => {
                let (mut hooks, anchors) = super::ci::parse_yaml::<Self>(source)?;
                hooks.has_anchors = anchors;
                hooks
            }
        })
    }
}

#[derive(Default)]
pub(super) struct Selection {
    pub(super) first: Option<Span>,
    pub(super) runnable: bool,
}

impl Analysis<'_> {
    pub(super) fn hook_config(&self) -> Option<&'static str> {
        HOOK_CONFIGS
            .into_iter()
            .find(|name| self.files.contains_key(*name))
    }

    fn hooks(&self) -> Result<&Hooks> {
        crate::cached(&self.hooks, || match self.hook_config() {
            Some(path) => Hooks::parse(path, &self.files[path]).with_context(|| path),
            None => Ok(Hooks::default()),
        })
    }

    fn toml_hooks(&self, path: &str) -> Result<Option<&Item>> {
        if !path.ends_with(".toml") {
            return Ok(None);
        }
        Ok(self.toml(path)?.tool_config("prek"))
    }

    pub(super) fn select_hook(&self, selector: &str, kind: Option<&str>) -> Result<Selection> {
        let mut selection = Selection::default();
        let Some(path) = self.hook_config() else {
            return Ok(selection);
        };
        let source = &self.files[path];
        let config = self.hooks()?;
        for (repo, hook, item) in config.entries(self.toml_hooks(path)?) {
            if hook.id.value != selector && hook.alias.as_deref() != Some(selector) {
                continue;
            }
            if selection.first.is_none() {
                let range = field_range(item, "id", &hook.id, source)?;
                let id = super::ci::string_range(source, range, &hook.id.value);
                selection.first = Some(Span::new(path, source, id));
            }
            // Other remote manifests can supply stages that override the root defaults.
            let stages = if hook.stages.is_empty()
                && (repo.repo.as_deref() == Some("local") || repo.is_remote(ty::REPO))
            {
                &config.default_stages
            } else {
                &hook.stages
            };
            if (runs_at(stages, "pre-commit") || runs_at(stages, "manual"))
                && kind.is_none_or(|tag| hook.accepts(tag))
            {
                selection.runnable = true;
                return Ok(selection);
            }
        }
        Ok(selection)
    }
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
        super::ci::yaml_range(value, source)
    }
}

fn runs_at(stages: &[String], stage: &str) -> bool {
    stages.is_empty()
        || stages
            .iter()
            .any(|s| s == stage || (s == "commit" && stage == "pre-commit"))
}

impl Hook {
    fn args(&self) -> impl Iterator<Item = &str> {
        self.args.iter().map(|arg| arg.value.as_str())
    }

    fn at_commit(&self, defaults: &[String]) -> bool {
        runs_at(
            if self.stages.is_empty() {
                defaults
            } else {
                &self.stages
            },
            "pre-commit",
        )
    }

    fn accepts(&self, kind: &str) -> bool {
        self.always_run || self.matches_type(kind)
    }

    fn matches_type(&self, kind: &str) -> bool {
        let tag =
            |s: &String| s == kind || matches!(s.as_str(), "file" | "text" | "non-executable");
        self.types.iter().all(tag)
            && self
                .types_or
                .as_ref()
                .is_none_or(|types| types.value.is_empty() || types.value.iter().any(tag))
            && !self.exclude_types.iter().any(tag)
    }
}

pub const MISSING: Rule = rule!(
    "PREK101",
    "missing-stub-hook",
    Fix::None,
    Check::Configured {
        primary: &["noxfile.py"],
        configs: &HOOK_CONFIGS,
        run: |_, inputs| check(inputs, &MISSING),
    },
);

pub const FILTERED: Rule = rule!(
    "PREK102",
    "filtered-stub-hook",
    Fix::None,
    Check::Configured {
        primary: &["noxfile.py"],
        configs: &HOOK_CONFIGS,
        run: |_, inputs| check(inputs, &FILTERED),
    },
);

fn check(inputs: &Analysis, rule: &Rule) -> Result<Vec<Violation>> {
    let Some(file) = inputs.nox()? else {
        return Ok(vec![]);
    };
    let Some(primary) = file.first_call_span(STUBS) else {
        return Ok(vec![]);
    };
    let mut findings = Vec::new();
    for selector in ["license-tools", "ruff-check", "ruff-format"] {
        let Selection { first, runnable } = inputs.select_hook(selector, Some("pyi"))?;
        let missing = first.is_none();
        if missing != (rule.code == MISSING.code) || runnable {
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
        let related = match (first, selector) {
            (None, "ruff-format") => inputs.select_hook("ruff-check", None)?.first,
            (None, "ruff-check") => inputs.select_hook("ruff-format", None)?.first,
            (first, _) => first,
        };
        let path = inputs.hook_config().unwrap_or(".pre-commit-config.yaml");
        findings.push(Violation {
            primary: primary.clone(),
            related,
            message,
            help: format!("{help} in `{path}`"),
            replacement: None,
        });
    }
    Ok(findings)
}
