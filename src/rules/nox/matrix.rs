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

use super::{
    Check, Finding, Fix, NoxFile, Project, Rule, Span, keyword, literal, nodes, sync::test_calls,
};
use crate::rules::{
    numeric_version,
    package::{PATH, python_minor},
};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

pub const VERSION: Rule = Rule {
    code: "NOX109",
    name: "unsupported-test-python",
    explanation: include_str!("../../../docs/rules/NOX109.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Nox(|file, project, _| check(file, project)),
};

fn interpreter<'a>(call: Node<'a>, source: &str) -> Option<Node<'a>> {
    let statement = call.parent()?;
    let definition = statement.parent()?.parent()?;
    let decorated = definition.parent()?;
    if statement.kind() != "expression_statement"
        || definition.kind() != "function_definition"
        || decorated.kind() != "decorated_definition"
        || decorated.parent()?.kind() != "module"
    {
        return None;
    }
    for decorator in decorated
        .named_children(&mut decorated.walk())
        .filter(|n| n.kind() == "decorator")
    {
        let expr = decorator.named_child(0)?;
        if !expr
            .child_by_field_name("function")
            .is_some_and(|f| &source[f.byte_range()] == "nox.session")
        {
            continue;
        }
        return python(expr, source);
    }
    None
}

pub(super) fn python<'a>(expr: Node<'a>, source: &str) -> Option<Node<'a>> {
    let args = expr.child_by_field_name("arguments")?;
    for arg in args.named_children(&mut args.walk()) {
        if let Some(("python", value)) = keyword(arg, source) {
            return Some(value);
        }
    }
    None
}

// A matrix can be shared by multiple test sessions. Any other use makes it ambiguous.
pub(super) fn resolve<'a>(file: &'a NoxFile, values: &[Node<'a>]) -> BTreeMap<usize, Node<'a>> {
    let source = file.source;
    let mut result = BTreeMap::new();
    let mut named = BTreeMap::new();
    for &value in values {
        result.insert(value.start_byte(), value);
        if value.kind() == "identifier" {
            named
                .entry(&source[value.byte_range()])
                .or_insert((value.start_byte(), None));
        }
    }
    if named.is_empty() {
        return result;
    }
    for id in nodes(&file.tree)
        .filter(|n| n.kind() == "identifier" && !result.contains_key(&n.start_byte()))
    {
        let name = &source[id.byte_range()];
        let Some((before, definition)) = named.get_mut(name) else {
            continue;
        };
        let assignment = id.parent().unwrap();
        if definition.is_none()
            && assignment.kind() == "assignment"
            && assignment.child_by_field_name("left") == Some(id)
            && assignment
                .parent()
                .and_then(|n| n.parent())
                .is_some_and(|n| n.kind() == "module")
            && assignment.end_byte() < *before
        {
            *definition = assignment.child_by_field_name("right");
        } else {
            named.remove(name);
        }
    }
    for value in result.values_mut().filter(|v| v.kind() == "identifier") {
        if let Some((_, Some(definition))) = named.get(&source[value.byte_range()]) {
            *value = *definition;
        }
    }
    result
}

fn check(file: &NoxFile, project: &Project) -> Vec<Finding> {
    let Some((floor, requirement)) = project.python_minimum() else {
        return vec![];
    };
    let Some([3, minimum, ..]) = numeric_version(floor) else {
        return vec![];
    };
    let source = file.source;
    let mut findings = Vec::new();
    let values: Vec<_> = test_calls(file)
        .filter_map(|(call, _)| interpreter(call, source))
        .collect();
    let mut seen = BTreeSet::new();
    for expr in resolve(file, &values).into_values() {
        if !seen.insert(expr.start_byte()) {
            continue;
        }
        let entries = match expr.kind() {
            "string" => vec![expr],
            "list" | "tuple" => expr.named_children(&mut expr.walk()).collect(),
            _ => continue,
        };
        let Some(versions) = entries
            .iter()
            .map(|&item| python_minor(literal(item, source)?))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let keep = versions.iter().any(|&v| v >= minimum);
        for (i, minor) in versions.into_iter().enumerate() {
            if minor >= minimum {
                continue;
            }
            let mut range = entries[i].byte_range();
            let mut replacement = None;
            if keep
                && expr.kind() == "list"
                && let Some(next) = entries.get(i + 1)
                && source[range.end..next.start_byte()].trim_end_matches([' ', '\t']) == ","
            {
                range.end = next.start_byte();
                replacement = Some(String::new());
            }
            findings.push(Finding {
                code: VERSION.code,
                severity: Default::default(),
                primary: Span::new("noxfile.py", source, range),
                related: Some(Span::new(PATH, project.doc.raw(), requirement.clone())),
                message: format!(
                    "MQT Nox requests Python 3.{minor} below the project minimum of {floor}"
                ),
                help: "Update the session interpreters or revise requires-python".into(),
                replacement,
            });
        }
    }
    findings
}
