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

use super::{Check, Fix, Project, Rule, nodes, package};
use crate::diagnostic::{Finding, Span};
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::ops::Range;
use tree_sitter::{Node, Tree};

pub(super) mod renovate;
pub mod sdk;

pub const PATH: &str = "cmake/ExternalDependencies.cmake";

pub const MINIMUM: Rule = Rule {
    code: "CMAKE101",
    name: "fetch-below-minimum",
    explanation: include_str!("../../docs/rules/CMAKE101.md"),
    default: false,
    fix: Fix::None,
    check: Check::Cmake(|file| file.check(&MINIMUM)),
};

pub const VERSION: Rule = Rule {
    code: "CMAKE102",
    name: "stale-fetch-version",
    explanation: include_str!("../../docs/rules/CMAKE102.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Cmake(|file| file.check(&VERSION)),
};

pub const CORE: Rule = Rule {
    code: "CORE103",
    name: "incompatible-core-discovery",
    explanation: include_str!("../../docs/rules/CORE103.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::CmakeProject(|file, project| file.core_discovery(project).into_iter().collect()),
};

struct Version<'a> {
    text: &'a str,
    parts: [u32; 4],
    range: Range<usize>,
}

impl<'a> Version<'a> {
    fn parse(source: &'a str, value: Node, revision: bool) -> Option<Self> {
        let mut range = value.byte_range();
        if source[range.clone()].starts_with('"') {
            range = range.start + 1..range.end - 1;
        }
        let mut text = &source[range.clone()];
        if revision {
            if text.len() == 40 && text.bytes().all(|c| c.is_ascii_hexdigit()) {
                let rest = source[value.end_byte()..].lines().next()?.trim_end();
                text = rest.trim_start().strip_prefix("# tag=")?;
                range.end = value.end_byte() + rest.len();
                range.start = range.end - text.len();
            }
            text = text.strip_prefix('v').unwrap_or(text);
            if !text.contains('.') {
                return None;
            }
        }
        let parts = super::numeric_version(text)?;
        Some(Self { text, parts, range })
    }
}

struct Pin<'a> {
    name: &'a str,
    minimum: Version<'a>,
    revision: Version<'a>,
    version: Option<Version<'a>>,
    finds_core: bool,
}

pub struct Dependencies<'a> {
    source: &'a str,
    pins: Vec<Pin<'a>>,
    tree: Option<Tree>,
    links: Vec<renovate::Link<'a>>,
}

fn argument<'a>(source: &'a str, node: Node) -> &'a str {
    let text = &source[node.byte_range()];
    text.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(text)
}

fn parse(source: &str, path: &str, skipped: &mut Vec<String>) -> Result<Option<Tree>> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_cmake::LANGUAGE.into())?;
    let tree = parser
        .parse(source, None)
        .context("CMake parser interrupted")?;
    if tree.root_node().has_error() {
        skipped.push(format!("Cannot parse {path}"));
        return Ok(None);
    }
    Ok(Some(tree))
}

fn commands<'a>(
    tree: &'a Tree,
    source: &'a str,
) -> impl Iterator<Item = (&'a str, Node<'a>, Node<'a>)> {
    nodes(tree)
        .filter(|n| n.kind() == "normal_command")
        .filter_map(|command| {
            let name = &source[command.named_child(0)?.byte_range()];
            Some((name, command, command.named_child(1)?))
        })
}

pub(crate) const ROOT: &str = "CMakeLists.txt";

pub(crate) fn cmake_minimum<'a>(
    source: &'a str,
    skipped: &mut Vec<String>,
) -> Result<Option<&'a str>> {
    let Some(tree) = parse(source, ROOT, skipped)? else {
        return Ok(None);
    };
    let mut minimum = None;
    for (name, command, list) in commands(&tree, source) {
        if !name.eq_ignore_ascii_case("cmake_minimum_required") {
            continue;
        }
        let mut cursor = list.walk();
        let mut args = list
            .named_children(&mut cursor)
            .filter(|n| n.kind() == "argument")
            .map(|n| argument(source, n));
        if minimum.is_some()
            || command.parent() != Some(tree.root_node())
            || args.next() != Some("VERSION")
        {
            return Ok(None);
        }
        minimum = args.next().and_then(|range| range.split("...").next());
    }
    Ok(minimum)
}

type Bindings<'a> = BTreeMap<&'a str, Option<(Node<'a>, Node<'a>)>>;

fn binding<'a>(values: &Bindings<'a>, key: &str, usage: Node) -> Option<Node<'a>> {
    let (value, scope) = (*values.get(key)?)?;
    let mut ancestors = std::iter::successors(usage.parent(), |n| n.parent());
    (value.end_byte() < usage.start_byte() && ancestors.any(|n| n == scope)).then_some(value)
}

impl<'a> Dependencies<'a> {
    pub fn parse(source: &'a str, rules: &[&Rule], skipped: &mut Vec<String>) -> Result<Self> {
        let mut file = Self {
            source,
            pins: vec![],
            tree: parse(source, PATH, skipped)?,
            links: vec![],
        };
        let Some(tree) = &file.tree else {
            return Ok(file);
        };
        let all = rules.iter().any(|r| matches!(r.check, Check::Cmake(_)));
        let core = rules
            .iter()
            .any(|r| matches!(r.check, Check::CmakeProject(_)));
        let links = rules.iter().any(|r| r.code == renovate::REPOSITORY.code)
            && source.contains("# renovate:");
        if !all && !core && !links {
            return Ok(file);
        }
        let mut values = BTreeMap::new();
        let mut fetched = BTreeMap::new();
        let mut declarations = vec![];
        for (name, command, list) in commands(tree, source) {
            let mut cursor = list.walk();
            let mut args = list
                .named_children(&mut cursor)
                .filter(|n| n.kind() == "argument");
            if name.eq_ignore_ascii_case("set") || name.eq_ignore_ascii_case("unset") {
                let Some(key) = args.next() else { continue };
                let key = argument(source, key);
                let mut value = args.next();
                if name.eq_ignore_ascii_case("unset")
                    || args.next().is_some_and(|n| argument(source, n) != "CACHE")
                {
                    value = None;
                }
                let binding = value.zip(command.parent());
                values
                    .entry(key)
                    .and_modify(|v| *v = None)
                    .or_insert(binding);
            } else if name.eq_ignore_ascii_case("FetchContent_Declare") {
                let args: Vec<_> = args.map(|n| argument(source, n)).collect();
                let mut options = args.iter().copied();
                if let Some(package) = options.next()
                    && options.any(|arg| arg == "GIT_TAG")
                    && let Some(prefix) = options
                        .next()
                        .and_then(|tag| tag.strip_prefix("${"))
                        .and_then(|s| s.strip_suffix("_REV}"))
                {
                    let finds_core = prefix == "MQT_CORE"
                        && package == "mqt-core"
                        && options.any(|arg| arg == "FIND_PACKAGE_ARGS")
                        && options.eq(["${MQT_CORE_MINIMUM_VERSION}"]);
                    fetched.entry(prefix).or_insert((command, finds_core));
                }
                if links {
                    declarations.push((command, args));
                }
            }
        }
        if links {
            file.links = renovate::links(source, &values, declarations);
        }
        for (name, (fetch, finds_core)) in fetched {
            if !(all || core && finds_core) {
                continue;
            }
            let minimum = format!("{name}_MINIMUM_VERSION");
            if !values.contains_key(minimum.as_str()) {
                continue;
            }
            let read = |key: &str, rev| {
                let value = binding(&values, key, fetch)?;
                Version::parse(source, value, rev)
            };
            let (Some(minimum), Some(revision)) =
                (read(&minimum, false), read(&format!("{name}_REV"), true))
            else {
                skipped.push(format!(
                    "Unresolved {name} fetch revision or minimum in {PATH}"
                ));
                continue;
            };
            file.pins.push(Pin {
                finds_core,
                name,
                minimum,
                revision,
                version: read(&format!("{name}_VERSION"), false),
            });
        }
        Ok(file)
    }

    fn core_discovery(&self, project: &Project) -> Option<Finding> {
        let pin = self.pins.iter().find(|p| p.finds_core)?;
        let build = project.core_requirement(&["build-system", "requires"])?;
        let minimum = &pin.minimum;
        if !minimum.text.contains('.') {
            return None;
        }
        let [major, minor, patch, tweak] = minimum.parts;
        // Core exports SameMinorVersion. Even a newer installed minor can trigger a fallback.
        if build.line == format!("{major}.{minor}") {
            let exact = build
                .spec
                .strip_prefix("==")?
                .rsplit_once('.')?
                .1
                .parse::<u32>()
                .ok()?;
            if [exact, 0] >= [patch, tweak] {
                return None;
            }
        }
        let revision = &pin.revision;
        let replacement = (revision.parts[0] == major
            && revision.parts[1] > minor
            && build.spec.strip_prefix("~=") == Some(revision.text))
        .then(|| revision.text.to_owned());
        Some(Finding {
            code: CORE.code,
            severity: Default::default(),
            primary: Span::new(PATH, self.source, minimum.range.clone()),
            related: Some(Span::new(package::PATH, project.doc.raw(), build.range)),
            message: format!(
                "CMake requests MQT Core {} but the build requires mqt-core{}",
                minimum.text, build.spec
            ),
            help: "Align FIND_PACKAGE_ARGS with the Core wheel to avoid a source build".into(),
            replacement,
        })
    }

    fn check(&self, rule: &Rule) -> Vec<Finding> {
        let mut findings = Vec::new();
        for Pin {
            name,
            minimum,
            revision,
            version,
            ..
        } in &self.pins
        {
            let span = |v: &Version| Span::new(PATH, self.source, v.range.clone());
            if revision.parts < minimum.parts {
                if rule.code == MINIMUM.code {
                    findings.push(Finding {
                        code: rule.code,
                        severity: Default::default(),
                        primary: span(revision),
                        related: Some(span(minimum)),
                        message: format!(
                            "{name} fetches {} below the minimum {}",
                            revision.text, minimum.text
                        ),
                        help: "Update the fetch revision or review the required minimum".into(),
                        replacement: None,
                    });
                }
            } else if rule.code == VERSION.code
                && let Some(version) = version
                && version.parts != revision.parts
            {
                findings.push(Finding {
                    code: rule.code,
                    severity: Default::default(),
                    primary: span(version),
                    related: Some(span(revision)),
                    message: format!(
                        "{name}_VERSION declares {} but the fetch selects {}",
                        version.text, revision.text
                    ),
                    help: "Check the release annotation before aligning the cached version".into(),
                    replacement: Some(revision.text.into()),
                });
            }
        }
        findings
    }
}
