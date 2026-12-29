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

pub(super) mod matrix;
pub(super) mod script;
mod sync;
pub use sync::{PYTEST_COV, SELECTOR};

use super::{Check, Fix, Project, Rule, nodes};
use crate::diagnostic::{Source, Span, Violation};
use anyhow::{Result, ensure};
use std::{
    cell::OnceCell,
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};
use tree_sitter::Node;

pub const RULE: Rule = rule!(
    "NOX101",
    "missing-dependency-group",
    Fix::None,
    Check::Nox(|file, inputs, skipped| Ok(check(file, inputs.project()?, skipped, &RULE))),
);

pub const SPELLING: Rule = rule!(
    "NOX103",
    "nox-group-spelling",
    Fix::Safe,
    Check::Nox(|file, inputs, skipped| Ok(check(file, inputs.project()?, skipped, &SPELLING))),
);

pub const SEQUENCE: Rule = rule!(
    "NOX106",
    "string-session-argument",
    Fix::Migration,
    Check::Script(|file| Ok(sequences(file))),
);

fn sequence_arguments<'a>(file: &'a NoxFile) -> Vec<(&'a str, &'a str, Node<'a>)> {
    let source = file.source.text;
    let mut arguments = Vec::new();
    for call in file.all_calls() {
        let Some(helper) = call
            .child_by_field_name("function")
            .and_then(|f| source[f.byte_range()].strip_prefix("mqt.nox."))
        else {
            continue;
        };
        let Some(args) = call.child_by_field_name("arguments") else {
            continue;
        };
        for arg in args.named_children(&mut args.walk()) {
            let Some((name, value)) = keyword(arg, source) else {
                continue;
            };
            let accepts_sequence = matches!(
                (helper, name),
                ("tests" | "utils.install", "groups")
                    | ("tests" | "utils.run_pytest", "extra_deps")
                    | (
                        "tests" | "minimums" | "qiskit" | "docs" | "utils.install",
                        "install_args"
                    )
                    | (
                        "tests" | "minimums" | "qiskit" | "utils.run_pytest",
                        "pytest_args"
                    )
                    | ("docs" | "utils.run_sphinx", "sphinx_args")
                    | ("stubs", "stubgen_args")
            );
            if accepts_sequence {
                arguments.push((helper, name, value));
            }
        }
    }
    arguments
}

fn token<'s>(value: Node, source: &'s str, name: &str) -> Option<&'s str> {
    literal(value, source).filter(|s| match name {
        "groups" => super::package::valid_name(s),
        "stubgen_args" if s.contains(char::is_whitespace) => {
            super::bind::patterns::single_argument(s)
        }
        _ => !s.is_empty() && !s.contains(char::is_whitespace),
    })
}

// Read single tokens as they will appear after NOX106 or BIND102 wraps them.
pub(super) fn sequence<'t>(value: Node<'t>, source: &str, name: &str) -> Option<Vec<Node<'t>>> {
    match value.kind() {
        "string" => token(value, source, name).map(|_| vec![value]),
        "list" | "tuple" => Some(
            value
                .named_children(&mut value.walk())
                .filter(|n| n.kind() != "comment")
                .collect(),
        ),
        _ => None,
    }
}

fn sequences(file: &NoxFile) -> Vec<Violation> {
    let source = file.source.text;
    let mut findings = Vec::new();
    for (_, name, value) in sequence_arguments(file) {
        let raw = &source[value.byte_range()];
        if value.kind() != "string" || !raw.starts_with(['\'', '"']) {
            continue;
        }
        let item = token(value, source, name);
        // BIND106 owns the entire keyword when wrapping it would still be wrong.
        if name == "stubgen_args" && item.is_some_and(super::bind::output_flag) {
            continue;
        }
        let replacement = item.map(|_| format!("[{raw}]"));
        findings.push(Violation {
            primary: file.source.span(value.byte_range()),
            message: format!("MQT Nox expands `{name}` one character at a time"),
            help: "Pass a list with one item per argument".into(),
            related: None,
            replacement,
        });
    }
    findings
}

pub(super) fn keyword<'s, 't>(arg: Node<'t>, source: &'s str) -> Option<(&'s str, Node<'t>)> {
    if arg.kind() != "keyword_argument" {
        return None;
    }
    let name = arg.child_by_field_name("name")?;
    Some((
        &source[name.byte_range()],
        arg.child_by_field_name("value")?,
    ))
}

pub(super) fn literal<'a>(node: Node, source: &'a str) -> Option<&'a str> {
    let raw = &source[node.byte_range()];
    if node.kind() != "string" || !raw.starts_with(['\'', '"']) || raw.len() < 2 {
        return None;
    }
    let value = raw.get(1..raw.len() - 1)?;
    (!value.contains(['\\', '\'', '"'])).then_some(value)
}

fn requested<'a>(call: Node, source: &'a str) -> Result<Vec<(&'a str, Range<usize>)>, &'a str> {
    let function = call
        .child_by_field_name("function")
        .ok_or(&source[call.byte_range()])?
        .byte_range();
    let helper = &source[function.clone()];
    let mut groups = match helper {
        "mqt.nox.tests" | "mqt.nox.minimums" | "mqt.nox.qiskit" => vec![("test", function)],
        "mqt.nox.docs" => vec![("docs", function)],
        "mqt.nox.stubs" => return Ok(vec![("build", function)]),
        "mqt.nox.utils.install" => vec![],
        _ => return Ok(vec![]),
    };
    let args = call.child_by_field_name("arguments").ok_or(helper)?;
    let mut build = None;
    for arg in args.named_children(&mut args.walk()) {
        let raw = &source[arg.byte_range()];
        if arg.kind() == "dictionary_splat" {
            return Err(raw);
        }
        let Some((name, value)) = keyword(arg, source) else {
            continue;
        };
        match name {
            "build_isolation" => match value.kind() {
                "false" => build = Some(("build", value.byte_range())),
                "true" => (),
                _ => return Err(raw),
            },
            "groups" => {
                if !matches!(helper, "mqt.nox.tests" | "mqt.nox.utils.install") {
                    return Err(raw);
                }
                groups.clear();
                for s in sequence(value, source, name).ok_or(raw)? {
                    let name = literal(s, source).ok_or(raw)?;
                    if name.is_empty()
                        || !name
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                    {
                        return Err(raw);
                    }
                    groups.push((name, s.start_byte() + 1..s.end_byte() - 1));
                }
            }
            _ => (),
        }
    }
    groups.extend(build);
    Ok(groups)
}

pub struct NoxFile<'a> {
    pub(super) source: Source<'a>,
    tree: tree_sitter::Tree,
    sessions: OnceCell<Sessions<'a>>,
    script: OnceCell<Option<script::Script>>,
    pub(super) patterns: OnceCell<Vec<(String, Range<usize>)>>,
}

impl<'a> NoxFile<'a> {
    fn all_calls(&self) -> impl Iterator<Item = Node<'_>> {
        nodes(&self.tree).filter(|n| n.kind() == "call")
    }

    pub(super) fn calls(&self, helper: &'static str) -> impl Iterator<Item = Node<'_>> {
        super::nodes_at(&self.tree, self.source.text, helper).filter_map(move |(_, f)| {
            let call = f.parent()?;
            (call.kind() == "call"
                && call.child_by_field_name("function") == Some(f)
                && &self.source.text[f.byte_range()] == helper)
                .then_some(call)
        })
    }

    pub(super) fn first_call_span(&self, helper: &'static str) -> Option<Span> {
        let function = self.calls(helper).next()?.child_by_field_name("function")?;
        Some(self.source.span(function.byte_range()))
    }

    pub(super) fn has_session(&self, selector: &str) -> Option<bool> {
        let sessions = self.sessions.get_or_init(|| session_names(self));
        let name = selector.split('(').next()?;
        // A literal registration such as project-3.14 wins over a versioned name.
        if sessions.names.contains_key(selector) || sessions.names.contains_key(name) {
            return Some(true);
        }
        let mut unknown = sessions.dynamic
            || sessions.imports.contains(name)
            || sessions.imports.contains(selector);
        // Both the session and the interpreter can contain hyphens.
        for (sep, _) in name.match_indices('-') {
            let base = &name[..sep];
            let version = &name[sep + 1..];
            unknown |= sessions.imports.contains(base);
            if let Some(versions) = sessions.names.get(base)
                && versions.as_ref().is_none_or(|v| v.contains(&version))
            {
                return Some(true);
            }
        }
        (!unknown).then_some(false)
    }

    pub fn parse(source: &'a str) -> Result<Self> {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&tree_sitter_python::LANGUAGE.into())?;
        let tree = parser
            .parse(source, None)
            .ok_or_else(|| anyhow::anyhow!("Python parser interrupted"))?;
        ensure!(!tree.root_node().has_error(), "Cannot parse noxfile.py");
        Ok(Self {
            source: Source::new("noxfile.py", source),
            tree,
            sessions: OnceCell::new(),
            script: OnceCell::new(),
            patterns: OnceCell::new(),
        })
    }
}

fn check(
    file: &NoxFile,
    project: &Project,
    skipped: &mut dyn FnMut(String, String),
    rule: &Rule,
) -> Vec<Violation> {
    let source = file.source.text;
    let mut findings = Vec::new();
    if rule.code == SPELLING.code && !source.contains("groups") {
        return findings;
    }
    for call in file.all_calls() {
        let groups = match requested(call, source) {
            Ok(groups) => groups,
            Err(input) => {
                if rule.code == RULE.code {
                    let helper = call.child_by_field_name("function").unwrap_or(call);
                    skipped(
                        format!(
                            "{} dynamic call at noxfile.py:{}",
                            RULE.code,
                            call.start_position().row + 1
                        ),
                        format!("{} {}({input})", RULE.code, &source[helper.byte_range()]),
                    );
                }
                continue;
            }
        };
        for (name, range) in groups {
            if rule.code == SPELLING.code {
                // Implicit groups point at a helper or a boolean, never a group literal.
                if &source[range.clone()] == name && super::package::valid_name(name) {
                    findings.extend(
                        project.spelling(&project.groups, name, || file.source.span(range)),
                    );
                }
            } else if !project.has_group(name) {
                findings.push(Violation {
                    help: "Correct the request or declare the group in pyproject.toml".into(),
                    primary: file.source.span(range),
                    related: project.group_table(),
                    message: format!("Nox requests undeclared dependency group `{name}`"),
                    replacement: None,
                });
            }
        }
    }
    findings
}

#[derive(Default)]
struct Sessions<'a> {
    // None means computed interpreters. An empty list means the base name only.
    names: BTreeMap<&'a str, Option<Vec<&'a str>>>,
    imports: BTreeSet<&'a str>,
    dynamic: bool,
}

/// Unknown registrations must not turn a generated session into a false positive.
fn session_names<'a>(file: &NoxFile<'a>) -> Sessions<'a> {
    let source = file.source.text;
    let text = |node: Node| &source[node.byte_range()];
    let mut decorators = vec!["nox.session".to_owned()];
    let mut sessions = Sessions::default();
    let mut matrices = Vec::new();
    for node in nodes(&file.tree) {
        if node.kind() == "wildcard_import" {
            sessions.dynamic = true;
        }
        if matches!(node.kind(), "import_statement" | "import_from_statement") {
            let from = node.child_by_field_name("module_name").map(text);
            for item in node.children_by_field_name("name", &mut node.walk()) {
                let name = text(item.child_by_field_name("name").unwrap_or(item));
                let alias = item.child_by_field_name("alias").map(text).unwrap_or(name);
                match (from, name) {
                    (None, "nox") => decorators.push(format!("{alias}.session")),
                    (Some("nox"), "session") => decorators.push(alias.to_owned()),
                    _ => {
                        sessions.imports.insert(alias);
                    }
                }
            }
            continue;
        }
        let expr = match node.kind() {
            "decorator" => node.named_child(0),
            "call" if node.parent().is_some_and(|p| p.kind() != "decorator") => Some(node),
            _ => continue,
        };
        let Some(expr) = expr else { continue };
        let func = text(expr.child_by_field_name("function").unwrap_or(expr));
        if !decorators.iter().any(|d| d == func) {
            continue;
        }
        match session_name(node, expr, source) {
            Some(name) => {
                if sessions.names.insert(name, Some(vec![])).is_some() {
                    sessions.dynamic = true;
                }
                if let Some(value) = matrix::python(expr, source) {
                    matrices.push((name, value));
                }
            }
            None => sessions.dynamic = true,
        }
    }
    let resolved = matrix::resolve(file, matrices.iter().map(|(_, node)| *node));
    for (name, node) in matrices {
        let value = resolved[&node.start_byte()];
        let versions = match value.kind() {
            "true" | "false" | "none" => continue,
            "string" => literal(value, source).map(|name| vec![name]),
            "list" | "tuple" => value
                .named_children(&mut value.walk())
                .filter(|v| v.kind() != "comment")
                .map(|v| literal(v, source))
                .collect::<Option<Vec<_>>>(),
            _ => None,
        };
        if versions.as_ref().is_some_and(Vec::is_empty) {
            sessions.names.remove(name);
        } else {
            sessions.names.insert(name, versions);
        }
    }
    sessions
}

fn session_name<'a>(node: Node, expr: Node, source: &'a str) -> Option<&'a str> {
    let decorated = node.parent()?;
    if node.kind() != "decorator" || decorated.parent()?.kind() != "module" {
        return None;
    }
    let definition = decorated.child_by_field_name("definition")?;
    let default = &source[definition.child_by_field_name("name")?.byte_range()];
    if let Some(args) = expr.child_by_field_name("arguments") {
        for arg in args.named_children(&mut args.walk()) {
            if arg.kind() == "dictionary_splat" {
                return None;
            }
            let Some(("name", value)) = keyword(arg, source) else {
                continue;
            };
            if value.kind() == "none" {
                return Some(default);
            }
            let name = literal(value, source)?;
            return Some(if name.is_empty() { default } else { name });
        }
    }
    Some(default)
}
