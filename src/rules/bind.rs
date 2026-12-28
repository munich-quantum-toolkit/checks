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

pub(super) mod patterns;

use super::{
    Check, Fix, NoxFile, Project, Rule,
    nox::{keyword, literal},
    package::{PATH, canonical, distribution, module_name, valid_name},
};
use crate::diagnostic::{Finding, Severity, Span};
use std::collections::{BTreeMap, BTreeSet};
use toml_edit::{Array, Value};
use tree_sitter::Node;

pub(super) const STUBS: &str = "mqt.nox.stubs";

pub const DEPENDENCY: Rule = Rule {
    code: "BIND101",
    name: "missing-nanobind",
    explanation: include_str!("../../docs/rules/BIND101.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::NoxProject(|project, file| Ok(dependency(project, file).into_iter().collect())),
};

pub const MODULES: Rule = Rule {
    code: "BIND102",
    name: "stubs-module-list",
    explanation: include_str!("../../docs/rules/BIND102.md"),
    default: false,
    fix: Fix::Safe,
    check: Check::Script(|file| Ok(modules(file))),
};

pub const COLLISION: Rule = Rule {
    code: "BIND103",
    name: "stub-output-collision",
    explanation: include_str!("../../docs/rules/BIND103.md"),
    default: false,
    fix: Fix::None,
    check: Check::Script(|file| Ok(collisions(file))),
};

pub const COVERAGE: Rule = Rule {
    code: "BIND104",
    name: "missing-extension-stub",
    explanation: include_str!("../../docs/rules/BIND104.md"),
    default: false,
    fix: Fix::None,
    check: Check::StubLayout(coverage),
};

pub const OUTPUT: Rule = Rule {
    code: "BIND106",
    name: "stubgen-output-option",
    explanation: include_str!("../../docs/rules/BIND106.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Script(|file| Ok(output(file))),
};

fn nanobind(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|s| canonical(distribution(s)) == "nanobind")
}

fn dependency(project: &Project, file: &NoxFile) -> Option<Finding> {
    let call = file.calls(STUBS).next()?;
    let build = project.group("build")?;
    let mut pending = vec!["build"];
    let mut seen = BTreeSet::new();
    while let Some(name) = pending.pop() {
        if !seen.insert(canonical(name)) {
            continue;
        }
        for item in project.group(name)? {
            if nanobind(item) {
                return None;
            }
            if !item.is_str() {
                pending.push(item.as_inline_table()?.get("include-group")?.as_str()?);
            }
        }
    }
    Some(Finding {
        code: DEPENDENCY.code,
        severity: Default::default(),
        primary: Span::new(PATH, project.doc.raw(), build.span()?),
        related: Some(Span::new(
            "noxfile.py",
            file.source,
            call.child_by_field_name("function")?.byte_range(),
        )),
        message: "The build group for stub generation omits nanobind".into(),
        help: "Include nanobind in the build group and refresh the uv lockfile".into(),
        replacement: add_requirement(project, build),
    })
}

fn add_requirement(project: &Project, build: &Array) -> Option<String> {
    let source = project.doc.raw();
    let mut requirements = project
        .doc
        .get("build-system")?
        .get("requires")?
        .as_array()?
        .iter()
        .filter(|v| nanobind(v));
    let requirement = requirements.next()?;
    if requirements.next().is_some() || requirement.as_str()?.contains([';', '@']) {
        return None;
    }
    let literal = &source[requirement.span()?];
    let span = build.span()?;
    let mut array = source[span.clone()].to_owned();
    if array.contains('#') || build.iter().any(|entry| !entry.is_str()) {
        return None;
    }
    if build.is_empty() {
        return Some(format!("[{literal}]"));
    }
    let gap = &source[span.start + 1..build.get(0)?.span()?.start];
    let separator = if gap.is_empty() { " " } else { gap };
    if let Some(next) = build
        .iter()
        .find(|item| canonical(distribution(item.as_str().unwrap())).as_str() > "nanobind")
    {
        array.insert_str(
            next.span()?.start - span.start,
            &format!("{literal},{separator}"),
        );
    } else {
        array.insert_str(
            build.iter().last()?.span()?.end - span.start,
            &format!(",{separator}{literal}"),
        );
    }
    Some(array)
}

#[derive(Default)]
struct StubCall<'a> {
    modules: Option<Node<'a>>,
    stubgen: Option<Node<'a>>,
    output_dir: Option<Node<'a>>,
    splat: bool,
}

impl StubCall<'_> {
    fn custom_output(&self, source: &str) -> bool {
        self.splat
            || self.output_dir.is_some_and(|n| n.kind() != "none")
            || self.stubgen.is_some_and(|args| {
                !matches!(args.kind(), "list" | "tuple")
                    || args.named_children(&mut args.walk()).any(|n| {
                        n.kind() != "comment"
                            && literal(n, source).is_none_or(|s| {
                                s.starts_with("-O") || s.starts_with("-o") || s.starts_with("--out")
                            })
                    })
            })
    }
}

fn arguments<'a>(call: Node<'a>, source: &str) -> Option<StubCall<'a>> {
    let args = call.child_by_field_name("arguments")?;
    let mut result = StubCall::default();
    for arg in args.named_children(&mut args.walk()) {
        result.splat |= arg.kind() == "dictionary_splat";
        let Some((name, value)) = keyword(arg, source) else {
            continue;
        };
        match name {
            "modules" => result.modules = Some(value),
            "output_dir" => result.output_dir = Some(value),
            "stubgen_args" => result.stubgen = Some(value),
            _ => (),
        }
    }
    Some(result)
}

fn modules(file: &NoxFile) -> Vec<Finding> {
    let source = file.source;
    let mut findings = Vec::new();
    for call in file.calls(STUBS) {
        let Some(StubCall {
            modules: supplied,
            splat,
            ..
        }) = arguments(call, source)
        else {
            continue;
        };
        let target = match supplied {
            None if splat => continue,
            None => call.child_by_field_name("function").unwrap(),
            Some(value) => value,
        };
        let raw = &source[target.byte_range()];
        let replacement = match target.kind() {
            _ if supplied.is_none() => None,
            "none" => None,
            "list" | "tuple"
                if target
                    .named_children(&mut target.walk())
                    .all(|n| n.kind() == "comment") =>
            {
                None
            }
            "string" if raw.starts_with(['\'', '"']) && raw.len() >= 2 => literal(target, source)
                .filter(|s| module_name(s))
                .map(|_| format!("[{raw}]")),
            _ => continue,
        };
        findings.push(Finding {
            code: MODULES.code,
            severity: Default::default(),
            primary: Span::new("noxfile.py", source, target.byte_range()),
            related: None,
            message: "Stub generation needs a nonempty sequence of module names".into(),
            help: "Pass a list such as modules=[\"mqt.demo.extension\"]".into(),
            replacement,
        });
    }
    findings
}

// BIND102 can wrap a single literal during the same check. Keep its meaning stable.
fn names<'a>(node: Node<'a>, source: &'a str) -> Vec<(&'a str, Node<'a>)> {
    let extract = |n| {
        let name = literal(n, source)?;
        module_name(name).then_some((name, n))
    };
    match node.kind() {
        "string" => extract(node).into_iter().collect(),
        "list" | "tuple" => node
            .named_children(&mut node.walk())
            .filter_map(extract)
            .collect(),
        _ => Vec::new(),
    }
}

fn collisions(file: &NoxFile) -> Vec<Finding> {
    let mut findings = Vec::new();
    for call in file.calls(STUBS) {
        let Some(list) = arguments(call, file.source).and_then(|a| a.modules) else {
            continue;
        };
        let mut seen: BTreeMap<&str, (&str, Node)> = BTreeMap::new();
        for (name, node) in names(list, file.source) {
            let base = name.rsplit('.').next().unwrap();
            if let Some((previous, first)) = seen.get(base) {
                findings.push(Finding {
                    code: COLLISION.code,
                    severity: Default::default(),
                    primary: Span::new("noxfile.py", file.source, node.byte_range()),
                    related: Some(Span::new("noxfile.py", file.source, first.byte_range())),
                    message: format!(
                        "Both `{previous}` and `{name}` generate stubs named `{base}`"
                    ),
                    help: "Remove duplicates or use separate output directories".into(),
                    replacement: None,
                });
            } else {
                seen.insert(base, (name, node));
            }
        }
    }
    findings
}

fn option<'a>(arg: &'a str, short: &str, long: &str) -> Option<&'a str> {
    if let Some(value) = arg.strip_prefix(short) {
        return Some(value.strip_prefix('=').unwrap_or(value));
    }
    let rest = arg.strip_prefix(long)?;
    if rest.is_empty() {
        Some("")
    } else {
        rest.strip_prefix('=')
    }
}

fn output(file: &NoxFile) -> Vec<Finding> {
    let source = file.source;
    let span = |n: Node| Span::new("noxfile.py", source, n.byte_range());
    let mut findings = Vec::new();
    for call in file.calls(STUBS) {
        let Some(StubCall {
            stubgen: Some(args),
            output_dir,
            splat,
            ..
        }) = arguments(call, source)
        else {
            continue;
        };
        if !matches!(args.kind(), "list" | "tuple") {
            continue;
        }
        for node in args.named_children(&mut args.walk()) {
            let Some(flag) = literal(node, source) else {
                continue;
            };
            let dir = option(flag, "-O", "--output-dir");
            if dir.is_none() && option(flag, "-o", "--output-file").is_none() {
                continue;
            }
            let keyword = args.parent().unwrap();
            let replacement = dir
                .filter(|_| {
                    !splat && output_dir.is_none() && !source[keyword.byte_range()].contains('#')
                })
                .and_then(|attached| match (flag, args.named_child_count()) {
                    ("-O" | "--output-dir", 2) => literal(args.named_child(1)?, source),
                    (_, 1) => Some(attached),
                    _ => None,
                })
                .filter(|s| {
                    !s.starts_with('-')
                        && !s.contains(':')
                        && crate::relative(std::path::Path::new(s)).is_ok_and(|p| !p.is_empty())
                })
                .map(|s| format!(r#"output_dir="{s}""#));
            let message = if dir.is_some() {
                "Overriding the stub directory can leave Nox formatting a different directory"
            } else {
                "A single output file is incompatible with recursive stub generation"
            };
            findings.push(Finding {
                code: OUTPUT.code,
                severity: Default::default(),
                primary: span(if replacement.is_some() { keyword } else { node }),
                related: output_dir.map(span),
                message: message.into(),
                help: "Use `output_dir` on `mqt.nox.stubs` to generate and format the same files"
                    .into(),
                replacement,
            });
        }
    }
    findings
}

fn coverage(file: &NoxFile, project: &Project, stubs: &BTreeSet<String>) -> Vec<Finding> {
    let Some(dist) = project
        .get(&["project", "name"])
        .and_then(|n| n.as_str())
        .filter(|s| valid_name(s))
    else {
        return Vec::new();
    };
    let dir = dist
        .split(['.', '-'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("/");
    let mut findings = Vec::new();
    for call in file.calls(STUBS) {
        let Some(list) = arguments(call, file.source)
            .filter(|a| !a.custom_output(file.source))
            .and_then(|a| a.modules)
        else {
            continue;
        };
        for (name, node) in names(list, file.source) {
            let base = name.rsplit('.').next().unwrap();
            let path = format!("python/{dir}/{base}");
            if stubs.contains(&format!("{path}.pyi"))
                || stubs.contains(&format!("{path}/__init__.pyi"))
            {
                continue;
            }
            findings.push(Finding {
                code: COVERAGE.code,
                severity: Severity::Warning,
                primary: Span::new("noxfile.py", file.source, node.byte_range()),
                related: None,
                message: format!("No generated stub for `{name}` under `python/{dir}`"),
                help: format!("Regenerate and commit `{path}.pyi` or `{path}/__init__.pyi`"),
                replacement: None,
            });
        }
    }
    findings
}
