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
    Check, Finding, Fix, NoxFile, Project, Rule, keyword, literal, requested, sequence_arguments,
};
use crate::{
    diagnostic::{Severity, Span},
    rules::package::{PATH, requires, specifier},
};
use std::collections::BTreeSet;

pub const SELECTOR: Rule = Rule {
    code: "NOX107",
    name: "unknown-sync-selector",
    explanation: include_str!("../../../docs/rules/NOX107.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Nox(|file, project, _| check(file, project)),
};

fn check(file: &NoxFile, project: &Project) -> Vec<Finding> {
    let source = file.source;
    if !source.contains("install_args") {
        return vec![];
    }
    let mut findings = Vec::new();
    for (helper, key, value) in sequence_arguments(file) {
        if key != "install_args" || !matches!(value.kind(), "tuple" | "list") {
            continue;
        }
        let Some(mut args) = value
            .named_children(&mut value.walk())
            .filter(|node| node.kind() != "comment")
            .map(|node| literal(node, source))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        // All helpers except minimums go through mqt.nox.utils.install.
        if helper != "minimums" {
            args.push("--no-dev");
        }
        findings.extend(super::super::selectors::check(
            &SELECTOR,
            "noxfile.py",
            source,
            &args,
            project,
        ));
    }
    findings
}

pub const PYTEST_COV: Rule = Rule {
    code: "NOX108",
    name: "missing-pytest-cov",
    explanation: include_str!("../../../docs/rules/NOX108.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::NoxProject(|project, file| Ok(coverage(project, file))),
};

pub(super) fn test_calls<'a>(
    file: &'a NoxFile,
) -> impl Iterator<Item = (tree_sitter::Node<'a>, tree_sitter::Node<'a>)> {
    let source = file.source;
    super::nodes(&file.tree)
        .filter(|n| n.kind() == "call")
        .filter_map(move |call| {
            let function = call.child_by_field_name("function")?;
            if !matches!(
                &source[function.byte_range()],
                "mqt.nox.tests" | "mqt.nox.minimums" | "mqt.nox.qiskit"
            ) {
                return None;
            }
            let args = call.child_by_field_name("arguments")?;
            let custom = args.named_children(&mut args.walk()).any(|arg| {
                arg.kind() == "dictionary_splat"
                    || matches!(
                        keyword(arg, source),
                        Some(("install_args" | "extra_deps", _))
                    )
            });
            (!custom).then_some((call, function))
        })
}

fn coverage(project: &Project, file: &NoxFile) -> Vec<Finding> {
    if project
        .get(&["project", "dependencies"])
        .and_then(|v| v.as_array())
        .is_some_and(|deps| deps.iter().any(|v| requires(v, "pytest-cov")))
    {
        return vec![];
    }
    let source = file.source;
    let mut seen = BTreeSet::new();
    let mut findings = Vec::new();
    for (call, function) in test_calls(file) {
        let Some(groups) = requested(call, source) else {
            continue;
        };
        if !groups
            .iter()
            .all(|(name, _)| project.group_contains(name, "pytest-cov") == Some(false))
        {
            continue;
        }
        let Some(&(name, _)) = groups.iter().find(|(name, _)| {
            *name != "build" && project.group_contains(name, "pytest") == Some(true)
        }) else {
            continue;
        };
        let group = project.group(name).unwrap();
        let range = group.span().unwrap();
        if !seen.insert(range.start) {
            continue;
        }
        let replacement = if group.iter().any(|item| {
            item.as_str()
                .and_then(|s| specifier(s, "pytest"))
                .is_some_and(|s| s.contains([';', '@']))
        }) {
            None
        } else {
            project.add_requirement(group, "pytest-cov", r#""pytest-cov""#)
        };
        findings.push(Finding {
            code: PYTEST_COV.code,
            severity: Severity::Warning,
            primary: Span::new(PATH, project.doc.raw(), range),
            related: Some(Span::new("noxfile.py", source, function.byte_range())),
            message: format!(
                "MQT Nox selects pytest from `{name}` without pytest-cov in its groups"
            ),
            help: "Include pytest-cov for --cov-config and refresh the uv lockfile".into(),
            replacement,
        });
    }
    findings
}
