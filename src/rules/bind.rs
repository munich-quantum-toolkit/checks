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
    Check, Fix, NoxFile, Project, Rule,
    package::{PATH, canonical, distribution},
};
use crate::diagnostic::{Finding, Span};
use regex::Regex;
use std::{collections::BTreeSet, sync::LazyLock};
use toml_edit::{Array, Value};

const STUBS: &str = "mqt.nox.stubs";

pub const DEPENDENCY: Rule = Rule {
    code: "BIND101",
    name: "missing-nanobind",
    explanation: include_str!("../../docs/rules/BIND101.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::NoxProject(|project, file| dependency(project, file).into_iter().collect()),
};

pub const MODULES: Rule = Rule {
    code: "BIND102",
    name: "stubs-module-list",
    explanation: include_str!("../../docs/rules/BIND102.md"),
    default: false,
    fix: Fix::Safe,
    check: Check::Script(|file| Ok(modules(file))),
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

fn modules(file: &NoxFile) -> Vec<Finding> {
    static IMPORT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*$").unwrap());
    let source = file.source;
    let mut findings = Vec::new();
    for call in file.calls(STUBS) {
        let Some(arguments) = call.child_by_field_name("arguments") else {
            continue;
        };
        let mut supplied = None;
        let mut splat = false;
        for arg in arguments.named_children(&mut arguments.walk()) {
            splat |= arg.kind() == "dictionary_splat";
            if arg.kind() == "keyword_argument"
                && arg
                    .child_by_field_name("name")
                    .is_some_and(|n| &source[n.byte_range()] == "modules")
            {
                supplied = arg.child_by_field_name("value");
            }
        }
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
            "string" if raw.starts_with(['\'', '"']) && raw.len() >= 2 => IMPORT
                .is_match(&raw[1..raw.len() - 1])
                .then(|| format!("[{raw}]")),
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
