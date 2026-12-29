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
    diagnostic::Span,
    rules::package::{PATH, requires, specifier},
    rules::tools::PYTEST_COV as COVERAGE_VERSION,
};
use std::collections::BTreeSet;

pub const SELECTOR: Rule = rule!(
    "NOX107",
    "unknown-sync-selector",
    Fix::Migration,
    Check::Nox(|file, project, _| check(file, project)),
);

fn arguments<'a>(value: tree_sitter::Node, source: &'a str) -> Option<Vec<&'a str>> {
    if !matches!(value.kind(), "tuple" | "list") {
        return None;
    }
    value
        .named_children(&mut value.walk())
        .filter(|n| n.kind() != "comment")
        .map(|n| literal(n, source))
        .collect()
}

fn check(file: &NoxFile, project: &Project) -> Vec<Finding> {
    let source = file.source;
    if !source.contains("install_args") {
        return vec![];
    }
    let mut findings = Vec::new();
    for (helper, key, value) in sequence_arguments(file) {
        if key != "install_args" {
            continue;
        }
        let Some(mut args) = arguments(value, source) else {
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
            "uv sync",
            &args,
            project,
        ));
    }
    findings
}

pub const PYTEST_COV: Rule = rule!(
    "NOX108",
    "missing-pytest-cov",
    Fix::Migration,
    Check::NoxProject(|project, file| Ok(coverage(project, file))),
);

pub(super) fn test_calls<'a>(
    file: &'a NoxFile,
    known: impl Fn(tree_sitter::Node<'a>) -> bool,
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
                    || match keyword(arg, source) {
                        Some(("install_args", value)) => !known(value),
                        Some(("extra_deps", _)) => true,
                        _ => false,
                    }
            });
            (!custom).then_some((call, function))
        })
}

fn has_plugin(deps: &toml_edit::Array) -> bool {
    deps.iter().any(|v| requires(v, "pytest-cov"))
}

fn extras_without_plugin(project: &Project) -> bool {
    if project.extras().is_none() {
        return false;
    }
    let Some(extras) = project.get(&["project", "optional-dependencies"]) else {
        return true;
    };
    let Some(table) = extras.as_table_like() else {
        return false;
    };
    !table
        .iter()
        .any(|(_, value)| value.as_array().is_none_or(has_plugin))
}

fn coverage(project: &Project, file: &NoxFile) -> Vec<Finding> {
    if project
        .get(&["project", "dependencies"])
        .and_then(|v| v.as_array())
        .is_some_and(has_plugin)
    {
        return vec![];
    }
    let source = file.source;
    let mut seen = BTreeSet::new();
    let mut findings = Vec::new();
    let known = |value| {
        arguments(value, source).is_some_and(|args| {
            args.iter().all(|arg| match *arg {
                "--no-editable" | "--frozen" | "--locked" | "--inexact" => true,
                "--all-extras" => extras_without_plugin(project),
                _ => false,
            })
        })
    };
    for (call, function) in test_calls(file, known) {
        let Some(groups) = requested(call, source) else {
            continue;
        };
        let Some(selected) = project.expanded_groups(groups.iter().map(|(name, _)| *name)) else {
            continue;
        };
        if selected.values().any(|group| has_plugin(group)) {
            continue;
        }
        let candidates = selected.into_iter().filter_map(|(name, group)| {
            if name.eq_ignore_ascii_case("build") {
                return None;
            }
            let mut pytest = group
                .iter()
                .filter_map(|item| specifier(item.as_str()?, "pytest"));
            let spec = pytest.next()?;
            let edit = if spec.contains([';', '@']) || pytest.next().is_some() {
                None
            } else {
                project.add_requirement(
                    group,
                    "pytest-cov",
                    &format!(r#""pytest-cov>={COVERAGE_VERSION}""#),
                )
            };
            Some((name, group, edit))
        });
        // A shared editable group can cover several calls, including a conditional one.
        let Some((name, group, edit)) = candidates.max_by_key(|(_, _, edit)| edit.is_some()) else {
            continue;
        };
        if !seen.insert(name) {
            continue;
        }
        let (at, replacement) = edit.unzip();
        let range = at.unwrap_or_else(|| group.span().unwrap());
        findings.push(Finding {
            code: PYTEST_COV.code,
            severity: Default::default(),
            primary: Span::new(PATH, project.doc.raw(), range),
            related: Some(Span::new("noxfile.py", source, function.byte_range())),
            message: format!(
                "MQT Nox selects pytest from `{name}` without pytest-cov in its groups"
            ),
            help: format!("Include pytest-cov>={COVERAGE_VERSION} for --cov-config and refresh the uv lockfile"),
            replacement,
        });
    }
    findings
}
