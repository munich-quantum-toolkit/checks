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

use super::{Check, Fix, Project, Rule};
use crate::diagnostic::{Finding, Span};
use anyhow::{Result, ensure};
use std::ops::Range;
use tree_sitter::Node;

pub const RULE: Rule = Rule {
    code: "NOX101",
    name: "missing-dependency-group",
    explanation: include_str!("../../docs/rules/NOX101.md"),
    default: true,
    fix: Fix::None,
    check: Check::Nox(check),
};

fn requested<'a>(call: Node, source: &'a str) -> Option<Vec<(&'a str, Range<usize>)>> {
    let args = call.child_by_field_name("arguments")?;
    let mut groups = vec![("test", call.child_by_field_name("function")?.byte_range())];
    let mut build = None;
    for arg in args.named_children(&mut args.walk()) {
        if arg.kind() == "dictionary_splat" {
            return None;
        }
        if arg.kind() != "keyword_argument" {
            continue;
        }
        let value = arg.child_by_field_name("value")?;
        match &source[arg.child_by_field_name("name")?.byte_range()] {
            "build_isolation" => match value.kind() {
                "false" => build = Some(("build", value.byte_range())),
                "true" => (),
                _ => return None,
            },
            "groups" => {
                if !matches!(value.kind(), "tuple" | "list") {
                    return None;
                }
                groups.clear();
                for s in value.named_children(&mut value.walk()) {
                    if s.kind() == "comment" {
                        continue;
                    }
                    if s.kind() != "string" {
                        return None;
                    }
                    let raw = &source[s.byte_range()];
                    if !raw.starts_with(['\'', '"']) || raw.len() < 3 {
                        return None;
                    }
                    let name = &raw[1..raw.len() - 1];
                    if !name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                    {
                        return None;
                    }
                    groups.push((name, s.start_byte() + 1..s.end_byte() - 1));
                }
            }
            _ => (),
        }
    }
    groups.extend(build);
    Some(groups)
}

fn check(source: &str, project: &Project, skipped: &mut Vec<String>) -> Result<Vec<Finding>> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_python::LANGUAGE.into())?;
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| anyhow::anyhow!("Python parser interrupted"))?;
    ensure!(!tree.root_node().has_error(), "Cannot parse noxfile.py");
    let mut findings = Vec::new();
    let mut cursor = tree.walk();
    loop {
        let call = cursor.node();
        if call.kind() == "call"
            && call
                .child_by_field_name("function")
                .is_some_and(|f| &source[f.byte_range()] == "mqt.nox.tests")
        {
            if let Some(groups) = requested(call, source) {
                for (name, range) in groups {
                    if !project.has_group(name) {
                        findings.push(Finding {
                            code: RULE.code,
                            severity: Default::default(),
                            help: "Correct the request or declare the group in pyproject.toml"
                                .into(),
                            primary: Span::new("noxfile.py", source, range),
                            related: project.group_table(),
                            message: format!("Nox requests undeclared dependency group `{name}`"),
                            replacement: None,
                        });
                    }
                }
            } else {
                skipped.push(format!(
                    "{} dynamic call at noxfile.py:{}",
                    RULE.code,
                    call.start_position().row + 1
                ));
            }
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return Ok(findings);
            }
        }
    }
}
