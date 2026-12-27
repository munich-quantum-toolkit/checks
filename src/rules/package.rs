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
use crate::diagnostic::{Finding, Span};
use regex::Regex;
use std::{collections::BTreeMap, sync::LazyLock};
use toml_edit::{Document, Item, Key, TableLike, Value};

pub const MISSING: Rule = Rule {
    code: "PKG101",
    name: "unknown-package-group",
    explanation: include_str!("../../docs/rules/PKG101.md"),
    default: false,
    fix: Fix::None,
    check: Check::Project(|project| project.check(&MISSING)),
};

pub const SPELLING: Rule = Rule {
    code: "PKG102",
    name: "group-reference-spelling",
    explanation: include_str!("../../docs/rules/PKG102.md"),
    default: false,
    fix: Fix::Safe,
    check: Check::Project(|project| project.check(&SPELLING)),
};

const PATH: &str = "pyproject.toml";

pub(super) fn canonical(name: &str) -> String {
    static SEPARATORS: LazyLock<Regex> = LazyLock::new(|| Regex::new("[-_.]+").unwrap());
    SEPARATORS.replace_all(name, "-").to_ascii_lowercase()
}

pub struct Project<'a> {
    pub(super) doc: Document<&'a str>,
    names: BTreeMap<String, Option<Key>>,
}

impl<'a> Project<'a> {
    pub fn parse(source: &'a str) -> Result<Self, toml_edit::TomlError> {
        let doc = Document::parse(source)?;
        let mut names = BTreeMap::new();
        if let Some(groups) = doc.get("dependency-groups").and_then(Item::as_table_like) {
            for (name, _) in groups.iter() {
                names
                    .entry(canonical(name))
                    .and_modify(|v| *v = None)
                    .or_insert_with(|| groups.key(name).cloned());
            }
        }
        Ok(Self { doc, names })
    }

    pub(super) fn has_group(&self, name: &str) -> bool {
        self.names.contains_key(&canonical(name))
    }

    pub(super) fn group_table(&self) -> Option<Span> {
        let key = self.doc.as_table().key("dependency-groups")?;
        Some(Span::new(PATH, self.doc.raw(), key.span()?))
    }

    fn check(&self, rule: &Rule) -> Vec<Finding> {
        let mut findings = Vec::new();
        if let Some(groups) = self
            .doc
            .get("dependency-groups")
            .and_then(Item::as_table_like)
        {
            for (_, group) in groups.iter() {
                for entry in group.as_array().into_iter().flatten() {
                    if let Some(value) =
                        entry.as_inline_table().and_then(|t| t.get("include-group"))
                    {
                        self.reference(value, "include-group", rule, &mut findings);
                    }
                }
            }
        }
        let Some(tool) = self.doc.get("tool") else {
            return findings;
        };
        if let Some(defaults) = tool
            .get("uv")
            .and_then(|uv| uv.get("default-groups"))
            .and_then(Item::as_array)
        {
            for group in defaults {
                self.reference(group, "default-groups", rule, &mut findings);
            }
        }
        let Some(wheel) = tool.get("cibuildwheel") else {
            return findings;
        };
        let mut visit = |table: &dyn TableLike| {
            if let Some(value) = table.get("test-groups").and_then(Item::as_value) {
                if let Some(array) = value.as_array() {
                    for group in array {
                        self.reference(group, "test-groups", rule, &mut findings);
                    }
                } else {
                    self.reference(value, "test-groups", rule, &mut findings);
                }
            }
        };
        if let Some(table) = wheel.as_table_like() {
            visit(table);
        }
        for platform in ["linux", "macos", "windows", "pyodide", "ios", "android"] {
            if let Some(table) = wheel.get(platform).and_then(Item::as_table_like) {
                visit(table);
            }
        }
        if let Some(overrides) = wheel.get("overrides") {
            for table in overrides.as_array_of_tables().into_iter().flatten() {
                visit(table);
            }
            for table in overrides
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_inline_table)
            {
                visit(table);
            }
        }
        findings
    }

    fn reference(&self, value: &Value, field: &str, rule: &Rule, findings: &mut Vec<Finding>) {
        static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\S+").unwrap());
        static VALID: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?$").unwrap());
        let (Some(raw), Some(span)) = (value.as_str(), value.span()) else {
            return;
        };
        let source = self.doc.raw();
        // Escapes and multiline strings do not have a one-to-one byte mapping.
        if source.get(span.start + 1..span.end - 1) != Some(raw) {
            return;
        }
        for part in NAME.find_iter(raw) {
            let name = part.as_str();
            if (field != "test-groups" && name != raw) || !VALID.is_match(name) {
                continue;
            }
            let start = span.start + 1 + part.start();
            let (message, help, replacement, related) = match self.names.get(&canonical(name)) {
                None if rule.code == MISSING.code => (
                    format!("`{field}` requests undeclared dependency group `{name}`"),
                    "Correct the reference or declare the group in [dependency-groups]",
                    None,
                    self.group_table(),
                ),
                Some(Some(key)) if rule.code == SPELLING.code && key.get() != name => (
                    format!(
                        "Use `{}` to match the declared spelling of `{name}`",
                        key.get()
                    ),
                    "Only case and separator spelling differ",
                    Some(key.get().into()),
                    key.span().map(|range| Span::new(PATH, source, range)),
                ),
                _ => continue,
            };
            findings.push(Finding {
                code: rule.code,
                severity: Default::default(),
                primary: Span::new(PATH, source, start..start + name.len()),
                related,
                message,
                help: help.into(),
                replacement,
            });
        }
    }
}
