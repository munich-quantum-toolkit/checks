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

use super::{Check, Fix, Project, Rule, nodes};
use crate::diagnostic::{Finding, Span};
use anyhow::{Context, Result, ensure};
use std::{cell::OnceCell, collections::BTreeSet, ops::Range};
use tree_sitter::Node;

pub const RULE: Rule = Rule {
    code: "NOX101",
    name: "missing-dependency-group",
    explanation: include_str!("../../docs/rules/NOX101.md"),
    default: true,
    fix: Fix::None,
    check: Check::Nox(|file, project, skipped| check(file, project, skipped, &RULE)),
};

pub const SPELLING: Rule = Rule {
    code: "NOX103",
    name: "nox-group-spelling",
    explanation: include_str!("../../docs/rules/NOX103.md"),
    default: false,
    fix: Fix::Safe,
    check: Check::Nox(|file, project, skipped| check(file, project, skipped, &SPELLING)),
};

fn requested<'a>(call: Node, source: &'a str) -> Option<Vec<(&'a str, Range<usize>)>> {
    let function = call.child_by_field_name("function")?.byte_range();
    let helper = &source[function.clone()];
    let mut groups = match helper {
        "mqt.nox.tests" | "mqt.nox.minimums" | "mqt.nox.qiskit" => vec![("test", function)],
        "mqt.nox.docs" => vec![("docs", function)],
        "mqt.nox.stubs" => return Some(vec![("build", function)]),
        "mqt.nox.utils.install" => vec![],
        _ => return Some(vec![]),
    };
    let args = call.child_by_field_name("arguments")?;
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
                if !matches!(helper, "mqt.nox.tests" | "mqt.nox.utils.install")
                    || !matches!(value.kind(), "tuple" | "list")
                {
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

pub struct NoxFile<'a> {
    pub(super) source: &'a str,
    tree: tree_sitter::Tree,
    sessions: OnceCell<Sessions<'a>>,
}

impl<'a> NoxFile<'a> {
    pub(super) fn calls(&self, helper: &'static str) -> impl Iterator<Item = Node<'_>> {
        nodes(&self.tree).filter(move |node| {
            node.kind() == "call"
                && node
                    .child_by_field_name("function")
                    .is_some_and(|f| &self.source[f.byte_range()] == helper)
        })
    }

    pub(super) fn has_session(&self, selector: &str) -> Option<bool> {
        let sessions = self.sessions.get_or_init(|| session_names(self));
        let name = selector.split('(').next()?;
        let base = name
            .rsplit_once('-')
            .filter(|(_, version)| {
                version
                    .trim_start_matches("pypy")
                    .starts_with(|c: char| c.is_ascii_digit())
            })
            .map_or(name, |(base, _)| base);
        // Keep literal names such as project-3.14 ahead of the versioned form.
        let candidates = [selector, name, base];
        if candidates.iter().any(|key| sessions.names.contains(key)) {
            return Some(true);
        }
        (!sessions.dynamic && !candidates.iter().any(|key| sessions.imports.contains(key)))
            .then_some(false)
    }

    pub fn parse(source: &'a str) -> Result<Self> {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&tree_sitter_python::LANGUAGE.into())?;
        let tree = parser
            .parse(source, None)
            .ok_or_else(|| anyhow::anyhow!("Python parser interrupted"))?;
        ensure!(!tree.root_node().has_error(), "Cannot parse noxfile.py");
        Ok(Self {
            source,
            tree,
            sessions: OnceCell::new(),
        })
    }
}

fn check(
    file: &NoxFile,
    project: &Project,
    skipped: &mut Vec<String>,
    rule: &Rule,
) -> Vec<Finding> {
    let source = file.source;
    let mut findings = Vec::new();
    if rule.code == SPELLING.code && !source.contains("groups") {
        return findings;
    }
    for call in nodes(&file.tree).filter(|n| n.kind() == "call") {
        let Some(groups) = requested(call, source) else {
            if rule.code == RULE.code {
                skipped.push(format!(
                    "{} dynamic call at noxfile.py:{}",
                    RULE.code,
                    call.start_position().row + 1
                ));
            }
            continue;
        };
        for (name, range) in groups {
            if rule.code == SPELLING.code {
                // Implicit groups point at a helper or a boolean, never a group literal.
                if &source[range.clone()] == name && super::package::valid_name(name) {
                    findings.extend(
                        project.spelling(rule, name, || Span::new("noxfile.py", source, range)),
                    );
                }
            } else if !project.has_group(name) {
                findings.push(Finding {
                    code: RULE.code,
                    severity: Default::default(),
                    help: "Correct the request or declare the group in pyproject.toml".into(),
                    primary: Span::new("noxfile.py", source, range),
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
    names: BTreeSet<&'a str>,
    imports: BTreeSet<&'a str>,
    dynamic: bool,
}

/// Unknown registrations must not turn a generated session into a false positive.
fn session_names<'a>(file: &NoxFile<'a>) -> Sessions<'a> {
    let source = file.source;
    let text = |node: Node| &source[node.byte_range()];
    let mut decorators = vec!["nox.session".to_owned()];
    let mut sessions = Sessions::default();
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
                sessions.names.insert(name);
            }
            None => sessions.dynamic = true,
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
            if arg.kind() != "keyword_argument"
                || &source[arg.child_by_field_name("name")?.byte_range()] != "name"
            {
                continue;
            }
            let value = arg.child_by_field_name("value")?;
            if value.kind() == "none" {
                return Some(default);
            }
            let raw = &source[value.byte_range()];
            if value.kind() != "string" || !raw.starts_with(['\'', '"']) {
                return None;
            }
            let name = &raw[1..raw.len() - 1];
            if name.contains(['\\', '\'', '"']) {
                return None;
            }
            return Some(if name.is_empty() { default } else { name });
        }
    }
    Some(default)
}

pub const DEPENDENCY: Rule = Rule {
    code: "NOX102",
    name: "missing-mqt-nox-dependency",
    explanation: include_str!("../../docs/rules/NOX102.md"),
    default: false,
    fix: Fix::None,
    check: Check::Script(check_dependency),
};

fn imports_mqt_nox(node: Node, source: &str) -> bool {
    if !matches!(node.kind(), "import_statement" | "import_from_statement") {
        return false;
    }
    let text = |item: Node| &source[item.byte_range()];
    let is_nox = |name: &str| {
        let mut parts = name.split('.').map(str::trim);
        parts.next() == Some("mqt") && parts.next() == Some("nox")
    };
    let from = node.child_by_field_name("module_name").map(text);
    from.is_some_and(is_nox)
        || node
            .children_by_field_name("name", &mut node.walk())
            .any(|item| {
                let name = text(item.child_by_field_name("name").unwrap_or(item));
                match from {
                    Some("mqt") => name == "nox",
                    None => is_nox(name),
                    _ => false,
                }
            })
}

fn check_dependency(file: &NoxFile) -> Result<Vec<Finding>> {
    #[derive(serde::Deserialize)]
    struct Script {
        #[serde(default)]
        dependencies: Vec<String>,
    }
    let source = file.source;
    let root = file.tree.root_node();
    let mut block = None;
    let mut import = None;
    for node in root.named_children(&mut root.walk()) {
        if import.is_none() && imports_mqt_nox(node, source) {
            import = Some(node.byte_range());
        }
        if node.kind() != "comment"
            || node.start_position().column != 0
            || source[node.byte_range()].trim_end_matches('\r') != "# /// script"
        {
            continue;
        }
        // PEP 723 uses the last closing marker in an uninterrupted comment block.
        let lines: Vec<_> = source[node.start_byte()..]
            .lines()
            .skip(1)
            .map_while(|line| {
                if line == "#" {
                    Some("")
                } else {
                    line.strip_prefix("# ")
                }
            })
            .collect();
        if let Some(end) = lines.iter().rposition(|line| *line == "///") {
            ensure!(block.is_none(), "Multiple script blocks in noxfile.py");
            block = Some((node.byte_range(), lines[..end].join("\n")));
        }
    }
    let (Some(range), Some((header, metadata))) = (import, block) else {
        return Ok(vec![]);
    };
    let script: Script =
        toml::from_str(&metadata).context("Invalid script metadata in noxfile.py")?;
    for requirement in script.dependencies {
        let name = super::package::distribution(&requirement);
        if super::package::canonical(name) == "mqt-nox" {
            return Ok(vec![]);
        }
    }
    Ok(vec![Finding {
        code: DEPENDENCY.code,
        severity: Default::default(),
        message: "Nox imports mqt.nox without declaring mqt-nox in script dependencies".into(),
        primary: Span::new("noxfile.py", source, range),
        related: Some(Span::new("noxfile.py", source, header)),
        help: "Add a compatible mqt-nox requirement to the inline dependencies".into(),
        replacement: None,
    }])
}
