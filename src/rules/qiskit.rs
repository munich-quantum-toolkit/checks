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

use super::{Check, CppFile, Fix, Rule};
use crate::diagnostic::{Finding, Span};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub const RELEASE: Rule = Rule {
    code: "QISKIT102",
    name: "adapter-header-version",
    explanation: include_str!("../../docs/rules/QISKIT102.md"),
    default: false,
    fix: Fix::None,
    check: Check::Cpp {
        applies,
        run: |file| check(file, &RELEASE),
    },
};

pub const DUPLICATE: Rule = Rule {
    code: "QISKIT103",
    name: "duplicate-adapter-minor",
    explanation: include_str!("../../docs/rules/QISKIT103.md"),
    default: false,
    fix: Fix::None,
    check: Check::Cpp {
        applies,
        run: |file| check(file, &DUPLICATE),
    },
};

pub const RANGE: Rule = Rule {
    code: "QISKIT104",
    name: "adapter-test-minimum",
    explanation: include_str!("../../docs/rules/QISKIT104.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Cpp {
        applies,
        run: |file| check(file, &RANGE),
    },
};

fn applies(path: &str, source: &str) -> bool {
    path.ends_with(".inc") && source.contains("MQT_QISKIT_VERSION(")
}

fn check(file: &CppFile, rule: &Rule) -> Vec<Finding> {
    // CMake reads one registration per line. Only the current generated range can be edited.
    static ROW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?m)^(MQT_QISKIT_VERSION)\((?<minor>[0-9]+), *(?<patch>[0-9]+), *",
            r#"(?<release>2\.[0-9]+\.[0-9]+), *"(?:>=(?<minimum>2\.[0-9]+\.[0-9]+),<3\.0\.0|[^"\r\n]+)"\)\r?$"#
        )).unwrap()
    });
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for row in ROW.captures_iter(file.source) {
        let name = row.get(1).unwrap();
        if file
            .tree
            .root_node()
            .descendant_for_byte_range(name.start(), name.end())
            .is_some_and(|node| node.kind() == "identifier")
        {
            groups
                .entry(row.name("minor").unwrap().as_str())
                .or_default()
                .push(row);
        }
    }

    let mut findings = Vec::new();
    let mut emit = |primary, related, message, help: &str, replacement| {
        findings.push(Finding {
            code: rule.code,
            primary: Span::new(file.path, file.source, primary),
            related: Some(Span::new(file.path, file.source, related)),
            message,
            help: help.into(),
            severity: Default::default(),
            replacement,
        });
    };
    for (minor, rows) in groups {
        if rule.code == DUPLICATE.code {
            for later in &rows[1..] {
                emit(
                    later.name("minor").unwrap().range(),
                    rows[0].name("minor").unwrap().range(),
                    format!("Qiskit 2.{minor} already has a translation unit"),
                    "Keep one reviewed registration per minor",
                    None,
                );
            }
            continue;
        }
        for row in &rows {
            let patch = row.name("patch").unwrap();
            let release = row.name("release").unwrap();
            let expected = format!("2.{minor}.{}", patch.as_str());
            // The runtime encodes each component in one byte. Leading zeros change C++ literals.
            let valid = [minor, patch.as_str()]
                .iter()
                .all(|n| n.parse::<u8>().is_ok_and(|value| value.to_string() == *n));
            if !valid || release.as_str() != expected {
                if rule.code == RELEASE.code {
                    emit(
                        row.name("minor").unwrap().start()..patch.end(),
                        release.range(),
                        format!(
                            "Invalid Qiskit dispatch minimum {expected} for headers {}",
                            release.as_str()
                        ),
                        "Match the header release and use decimal components from 0 through 255",
                        None,
                    );
                }
            } else if rule.code == RANGE.code
                && rows.len() == 1
                && let Some(lower) = row.name("minimum")
                && lower.as_str() != expected
            {
                emit(
                    lower.range(),
                    release.range(),
                    format!(
                        "Python tests start at {} but the adapter requires {expected}",
                        lower.as_str()
                    ),
                    "Check the supported releases before aligning the test minimum",
                    Some(expected),
                );
            }
        }
    }
    findings
}
