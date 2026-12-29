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
    package::{Pin, pin, requires},
};
use crate::diagnostic::{Source, Violation};
use regex::Regex;
use std::sync::LazyLock;
use toml_edit::Value;

pub const REQUIREMENTS: Rule = rule!(
    "CORE101",
    "incompatible-core-requirements",
    Fix::None,
    Check::Project(|project| check(project, &REQUIREMENTS)),
);

pub const EXCLUSION: Rule = rule!(
    "CORE102",
    "stale-core-exclusion",
    Fix::Migration,
    Check::Project(|project| check(project, &EXCLUSION)),
);

impl Project<'_> {
    pub(super) fn core_requirement(&self, path: &[&str]) -> Option<Pin<'_>> {
        pin(self.get(path)?.as_array()?, "mqt-core")
    }
}

fn check(project: &Project, rule: &Rule) -> Vec<Violation> {
    let mut findings = Vec::new();
    let Some(build) = project.core_requirement(&["build-system", "requires"]) else {
        return findings;
    };
    let runtime = project.core_requirement(&["project", "dependencies"]);
    let dependencies = project.group("build").map(|(_, deps)| deps);
    let group = dependencies.and_then(|deps| pin(deps, "mqt-core"));
    for (field, other) in [("runtime", &runtime), ("build group", &group)] {
        let Some(other) = other else { continue };
        if other.line == build.line {
            continue;
        }
        if rule.code == EXCLUSION.code {
            return findings;
        }
        findings.push(Violation {
            primary: project.source.span(other.range.clone()),
            related: Some(project.source.span(build.range.clone())),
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
        // An ambiguous group or Core requirement cannot establish a compatible ABI.
        if group.is_none()
            && dependencies.map_or_else(
                || project.has_group("build"),
                |deps| deps.iter().any(|entry| requires(entry, "mqt-core")),
            )
        {
            return findings;
        }
        project.wheel_values("repair-wheel-command", |value| {
            exclusions(value, &project.source, &runtime, &mut findings);
        });
    }
    findings
}

fn exclusions(value: &Value, file: &Source, runtime: &Pin, findings: &mut Vec<Violation>) {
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
    let words: Vec<_> = WORD.find_iter(&file.text[span.clone()]).collect();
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
        findings.push(Violation {
            primary: file.span(end - line.len()..end),
            related: Some(file.span(runtime.range.clone())),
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
