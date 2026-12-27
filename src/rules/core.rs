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
    package::{PATH, canonical},
};
use crate::diagnostic::{Finding, Span};
use regex::Regex;
use std::{ops::Range, sync::LazyLock};
use toml_edit::{Item, Value};

pub const REQUIREMENTS: Rule = Rule {
    code: "CORE101",
    name: "incompatible-core-requirements",
    explanation: include_str!("../../docs/rules/CORE101.md"),
    default: false,
    fix: Fix::None,
    check: Check::Project(|project| check(project, &REQUIREMENTS)),
};

pub const EXCLUSION: Rule = Rule {
    code: "CORE102",
    name: "stale-core-exclusion",
    explanation: include_str!("../../docs/rules/CORE102.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Project(|project| check(project, &EXCLUSION)),
};

/// A single, unconditional requirement bounded to one major.minor line.
struct Pin<'a> {
    line: &'a str,
    range: Range<usize>,
}

fn pin<'a>(table: Option<&'a Item>, field: &str) -> Option<Pin<'a>> {
    static SPEC: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(~=|==)\s*((?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*))\.([0-9]+|\*)$").unwrap()
    });
    let mut entries = table?.get(field)?.as_array()?.iter().filter_map(|value| {
        let text = value.as_str()?.trim();
        let name = text
            .split(|c: char| !c.is_ascii_alphanumeric() && !"-_.".contains(c))
            .next()?;
        (canonical(name) == "mqt-core").then(|| (value, text[name.len()..].trim_start()))
    });
    let (value, spec) = entries.next()?;
    let caps = SPEC.captures(spec)?;
    if entries.next().is_some() || (&caps[1] == "~=" && &caps[3] == "*") {
        return None;
    }
    Some(Pin {
        line: caps.get(2)?.as_str(),
        range: value.span()?,
    })
}

fn check(project: &Project, rule: &Rule) -> Vec<Finding> {
    let source = project.doc.raw();
    let mut findings = Vec::new();
    let Some(build) = pin(project.doc.get("build-system"), "requires") else {
        return findings;
    };
    let runtime = pin(project.doc.get("project"), "dependencies");
    let group = pin(project.doc.get("dependency-groups"), "build");
    for (field, other) in [("runtime", &runtime), ("build group", &group)] {
        let Some(other) = other else { continue };
        if other.line == build.line {
            continue;
        }
        if rule.code == EXCLUSION.code {
            return findings;
        }
        findings.push(Finding {
            code: REQUIREMENTS.code,
            severity: Default::default(),
            primary: Span::new(PATH, source, other.range.clone()),
            related: Some(Span::new(PATH, source, build.range.clone())),
            message: format!(
                "The {field} requires MQT Core {} but the build system requires {}",
                other.line, build.line
            ),
            help: "Choose a common MQT Core release line for the native build and its consumers"
                .into(),
            replacement: None,
        });
    }
    if rule.code == EXCLUSION.code
        && let Some(runtime) = runtime
    {
        project.wheel_values("repair-wheel-command", |value| {
            exclusions(value, source, &runtime, &mut findings);
        });
    }
    findings
}

fn exclusions(value: &Value, source: &str, runtime: &Pin, findings: &mut Vec<Finding>) {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"[^\s\\'"]+"#).unwrap());
    static LIBRARY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^libmqt-core-[a-zA-Z0-9_-]+\.so\.([0-9]+\.[0-9]+)$").unwrap()
    });
    let (Some(command), Some(span)) = (value.as_str(), value.span()) else {
        return;
    };
    if !command.trim_start().starts_with("auditwheel")
        || command.contains(['#', ';', '|', '&', '$', '`', '<', '>'])
    {
        return;
    }
    // Require one-to-one token positions across TOML line continuations.
    let words: Vec<_> = WORD.find_iter(&source[span.clone()]).collect();
    let [tool, subcommand, args @ ..] = words.as_slice() else {
        return;
    };
    if tool.as_str() != "auditwheel"
        || subcommand.as_str() != "repair"
        || !words
            .iter()
            .map(|m| m.as_str())
            .eq(command.split_ascii_whitespace())
    {
        return;
    }
    let mut args = args.iter();
    while let Some(option) = args.next() {
        let (word, library) = if option.as_str() == "--exclude" {
            let Some(name) = args.next() else { break };
            (name, name.as_str())
        } else if let Some(name) = option.as_str().strip_prefix("--exclude=") {
            (option, name)
        } else {
            continue;
        };
        let Some(caps) = LIBRARY.captures(library) else {
            continue;
        };
        let line = &caps[1];
        if line == runtime.line {
            continue;
        }
        let end = span.start + word.end();
        findings.push(Finding {
            code: EXCLUSION.code,
            severity: Default::default(),
            primary: Span::new(PATH, source, end - line.len()..end),
            related: Some(Span::new(PATH, source, runtime.range.clone())),
            message: format!(
                "The exclusion for `{library}` disagrees with MQT Core {}",
                runtime.line
            ),
            help: "Verify the shared library name in the Core wheel before updating auditwheel"
                .into(),
            replacement: runtime
                .line
                .starts_with("3.")
                .then(|| runtime.line.to_owned()),
        });
    }
}
