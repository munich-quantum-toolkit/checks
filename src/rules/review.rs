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

use super::{Analysis, CMAKE_ROOT, Check, Fix, Project, Rule, package::PATH};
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

// Prefer dependency files. A profile repository may link its root README.
const PROJECT_FILES: &[&str] = &{
    let [prek, yaml, yml, pyproject] = HOOK_CONFIGS;
    [
        pyproject,
        CMAKE_ROOT,
        "package.json",
        prek,
        yaml,
        yml,
        "README.md",
    ]
};

pub const RENOVATE: Rule = rule!(
    "REV101",
    "missing-renovate-config",
    Fix::Migration,
    Check::Configured {
        primary: PROJECT_FILES,
        configs: RENOVATE_CONFIGS,
        run: renovate,
    },
);

pub const TYPOS: Rule = rule!(
    "REV102",
    "missing-typos-hook",
    Fix::None,
    Check::Configured {
        primary: &[PATH],
        configs: &HOOK_CONFIGS,
        run: typos,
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

fn renovate(inputs: &Analysis) -> Result<Vec<Finding>> {
    let project = inputs.project()?;
    if has_renovate(inputs)? {
        return Ok(project.missing_waiver(
            &RENOVATE,
            "GH200",
            "We use Renovate instead of Dependabot",
        ));
    }
    let (path, source) = PROJECT_FILES
        .iter()
        .find_map(|&p| inputs.files.get_key_value(p))
        .unwrap();
    let range = project.waiver("GH200").map_or(0..0, |(range, _)| range);
    Ok(vec![Finding {
        code: RENOVATE.code,
        severity: Default::default(),
        message: "Missing local Renovate configuration".into(),
        primary: Span::new(path, source, range),
        related: None,
        help: "Add `.github/renovate.json5` and enable Renovate for this repository".into(),
        replacement: None,
    }])
}

fn typos(inputs: &Analysis) -> Result<Vec<Finding>> {
    let project = inputs.project()?;
    let Some((range, reason)) = project.waiver("PC160") else {
        return Ok(vec![]);
    };
    if !reason.as_str().is_some_and(|s| {
        s.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word.eq_ignore_ascii_case("typos"))
    }) || inputs.select_hook("typos", None)?.first.is_some()
    {
        return Ok(vec![]);
    }
    Ok(vec![Finding {
        code: TYPOS.code,
        severity: Default::default(),
        message: "PC160 mentions typos but no local `typos` hook was found".into(),
        primary: Span::new(PATH, project.doc.raw(), range),
        related: None,
        help: "Check the `typos` hook or update the repo-review waiver".into(),
        replacement: None,
    }])
}
