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

use super::{Check, Finding, Fix, NoxFile, Project, Rule, literal, sequence_arguments};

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
    for (key, value) in sequence_arguments(file) {
        if key != "install_args" || !matches!(value.kind(), "tuple" | "list") {
            continue;
        }
        let Some(args) = value
            .named_children(&mut value.walk())
            .filter(|node| node.kind() != "comment")
            .map(|node| literal(node, source))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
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
