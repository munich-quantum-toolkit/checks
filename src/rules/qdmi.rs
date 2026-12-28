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
    Check, Fix, Project, Rule,
    package::{PATH, module_name},
};
use crate::diagnostic::{Finding, Severity, Span};
use std::ops::Range;
use toml_edit::Item;

pub const ANCHOR: Rule = Rule {
    code: "QDMI101",
    name: "invalid-manifest-anchor",
    explanation: include_str!("../../docs/rules/QDMI101.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Project(invalid_anchors),
};

pub const LAYOUT: Rule = Rule {
    code: "QDMI102",
    name: "disjoint-manifest-directory",
    explanation: include_str!("../../docs/rules/QDMI102.md"),
    default: false,
    fix: Fix::None,
    check: Check::Project(layout),
};

pub const OVERLAP: Rule = Rule {
    code: "QDMI103",
    name: "overlapping-manifest-anchors",
    explanation: include_str!("../../docs/rules/QDMI103.md"),
    default: false,
    fix: Fix::None,
    check: Check::Project(overlap),
};

fn install_dir<'a>(project: &'a Project) -> Option<(&'a str, Range<usize>)> {
    let build = project.get(&["tool", "scikit-build"])?;
    if build.get("overrides").is_some() {
        return None;
    }
    let item = build.get("wheel")?.get("install-dir")?;
    let dir = item.as_str()?.trim_end_matches('/');
    dir.split('/')
        .all(|s| !matches!(s, "" | "." | "..") && !s.contains(['\\', '{', '}', '$', ':']))
        .then_some((dir, item.span()?))
}

fn anchors<'a>(project: &'a Project) -> impl Iterator<Item = (&'a str, &'a str, Range<usize>)> {
    project
        .get(&["project", "entry-points", "mqt.core.qdmi.manifests"])
        .and_then(Item::as_table_like)
        .into_iter()
        .flat_map(|entries| entries.iter())
        .filter_map(|(name, item)| Some((name, item.as_str()?, item.span()?)))
}

fn invalid_anchors(project: &Project) -> Vec<Finding> {
    let source = project.doc.raw();
    let entries: Vec<_> = anchors(project).collect();
    let mut findings = Vec::new();
    for (name, anchor, bytes) in &entries {
        if module_name(anchor) {
            continue;
        }
        let literal = &source[bytes.clone()];
        let replacement = (entries.len() == 1
            && anchor.contains('/')
            && !anchor.contains('.')
            && module_name(&anchor.replace('/', "."))
            && install_dir(project)
                .is_some_and(|(path, _)| std::path::Path::new(path).starts_with(anchor))
            && (literal == format!("'{anchor}'") || literal == format!("\"{anchor}\"")))
        .then(|| literal.replace('/', "."));
        findings.push(Finding {
            code: ANCHOR.code,
            severity: Severity::Error,
            primary: Span::new(PATH, source, bytes.clone()),
            related: None,
            message: format!("QDMI entry point `{name}` needs a dotted Python module name"),
            help: "Point to the package containing the installed .qdmi.json files".into(),
            replacement,
        });
    }
    findings
}

fn layout(project: &Project) -> Vec<Finding> {
    let Some((path, span)) = install_dir(project) else {
        return vec![];
    };
    let source = project.doc.raw();
    let mut findings = Vec::new();
    for (_, anchor, bytes) in anchors(project) {
        // CMake may install further subdirectories below the wheel prefix.
        if !module_name(anchor) || anchor.split('.').zip(path.split('/')).all(|(a, b)| a == b) {
            continue;
        }
        findings.push(Finding {
            code: LAYOUT.code,
            severity: Severity::Warning,
            primary: Span::new(PATH, source, bytes),
            related: Some(Span::new(PATH, source, span.clone())),
            message: format!(
                "QDMI anchor `{anchor}` lies outside the wheel install directory `{path}`"
            ),
            help: "Check that the wheel contains a .qdmi.json file under the advertised package"
                .into(),
            replacement: None,
        });
    }
    findings
}

fn overlap(project: &Project) -> Vec<Finding> {
    let mut entries: Vec<_> = anchors(project)
        .filter(|(_, name, _)| module_name(name))
        .collect();
    entries.sort_by_key(|(_, name, _)| *name);
    let source = project.doc.raw();
    let mut findings = Vec::new();
    let mut parent: Option<(&str, Range<usize>)> = None;
    for (_, anchor, bytes) in entries {
        let Some((other, span)) = parent.as_ref().filter(|(other, _)| {
            anchor == *other
                || anchor
                    .strip_prefix(*other)
                    .is_some_and(|s| s.starts_with('.'))
        }) else {
            parent = Some((anchor, bytes));
            continue;
        };
        findings.push(Finding {
            code: OVERLAP.code,
            severity: Severity::Warning,
            primary: Span::new(PATH, source, bytes),
            related: Some(Span::new(PATH, source, span.clone())),
            message: format!(
                "QDMI anchors `{other}` and `{anchor}` can register the same manifest twice"
            ),
            help: "Use one entry point per independent manifest tree".into(),
            replacement: None,
        });
    }
    findings
}
