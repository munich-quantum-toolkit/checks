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

use super::{Analysis, Check, Fix, Project, Rule, package::PATH};
use crate::{
    HOOK_CONFIGS,
    diagnostic::{Finding, Span},
};
use anyhow::{Context, Result};
use std::ops::Range;

// Renovate checks these paths in order, falling back to package.json.
pub(super) const RENOVATE_CONFIGS: &[&str] = &[
    "renovate.json",
    "renovate.jsonc",
    "renovate.json5",
    ".github/renovate.json",
    ".github/renovate.jsonc",
    ".github/renovate.json5",
    ".gitlab/renovate.json",
    ".gitlab/renovate.jsonc",
    ".gitlab/renovate.json5",
    ".renovaterc",
    ".renovaterc.json",
    ".renovaterc.jsonc",
    ".renovaterc.json5",
    "package.json",
];

pub const RENOVATE: Rule = rule!(
    "REV101",
    "missing-renovate-config",
    Fix::None,
    Check::Configured {
        primary: &[PATH],
        configs: RENOVATE_CONFIGS,
        run: |inputs| check(inputs.project()?, inputs, &RENOVATE),
    },
);

pub const TYPOS: Rule = rule!(
    "REV102",
    "missing-typos-hook",
    Fix::None,
    Check::Configured {
        primary: &[PATH],
        configs: &HOOK_CONFIGS,
        run: |inputs| check(inputs.project()?, inputs, &TYPOS),
    },
);

impl Project<'_> {
    pub(super) fn missing_waiver(&self, rule: &Rule, code: &str, reason: &str) -> Vec<Finding> {
        let Some(root) = self.get(&["tool", "repo-review"]) else {
            return vec![];
        };
        let ignore = root.get("ignore");
        if ignore.is_some_and(|t| t.get(code).is_some()) {
            return vec![];
        }
        let source = self.doc.raw();
        let setting = format!(r#"{code} = "{reason}""#);
        let (table, line) = match ignore {
            Some(item) if !item.as_table().is_some_and(|t| t.is_dotted()) => {
                (item, setting.clone())
            }
            _ => (root, format!("ignore.{setting}")),
        };
        let range = table.span().unwrap_or_default();
        let (range, replacement) = if table
            .as_table()
            .is_some_and(|t| !t.is_implicit() && !t.is_dotted())
        {
            super::lint::after_header(source, range, &line)
        } else {
            (range, None)
        };
        vec![Finding {
            code: rule.code,
            severity: Default::default(),
            primary: Span::new(PATH, source, range),
            related: None,
            message: format!("Missing repo-review waiver for `{code}`"),
            help: format!("Add `{setting}` to `[tool.repo-review.ignore]`"),
            replacement,
        }]
    }

    fn waiver(&self, code: &str) -> Option<(Range<usize>, &toml_edit::Item)> {
        let waivers = self
            .get(&["tool", "repo-review", "ignore"])?
            .as_table_like()?;
        Some((waivers.key(code)?.span()?, waivers.get(code)?))
    }
}

fn has_renovate(inputs: &Analysis) -> Result<bool> {
    for &name in RENOVATE_CONFIGS {
        if let Some(config) = inputs.files.get(name) {
            if name == "package.json" {
                let package: serde_json::Value =
                    serde_json::from_str(config).with_context(|| name)?;
                return Ok(package
                    .get("renovate")
                    .is_some_and(serde_json::Value::is_object));
            }
            return Ok(!config.trim().is_empty());
        }
    }
    Ok(false)
}

fn check(project: &Project, inputs: &Analysis, rule: &Rule) -> Result<Vec<Finding>> {
    let (waiver, tool, evidence) = if rule.code == RENOVATE.code {
        ("GH200", "Renovate", "Renovate configuration")
    } else {
        ("PC160", "typos", "`typos` hook")
    };
    let Some((range, reason)) = project.waiver(waiver) else {
        return Ok(vec![]);
    };
    if !reason.as_str().is_some_and(|s| {
        s.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word.eq_ignore_ascii_case(tool))
    }) {
        return Ok(vec![]);
    }
    let present = if rule.code == RENOVATE.code {
        has_renovate(inputs)?
    } else {
        inputs.select_hook(tool, None)?.first.is_some()
    };
    if present {
        return Ok(vec![]);
    }
    Ok(vec![Finding {
        code: rule.code,
        severity: Default::default(),
        message: format!("{waiver} mentions {tool} but no local {evidence} was found"),
        primary: Span::new(PATH, project.doc.raw(), range),
        related: None,
        help: format!("Check the {evidence} or update the repo-review waiver"),
        replacement: None,
    }])
}
