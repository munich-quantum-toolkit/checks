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

use super::{Check, CppFile, Fix, Rule, nodes};
use crate::diagnostic::{Finding, Span};

pub const PARENT: Rule = Rule {
    code: "CPP104",
    name: "parent-relative-include",
    explanation: include_str!("../../docs/rules/CPP104.md"),
    default: false,
    fix: Fix::None,
    check: Check::Cpp {
        applies: |_, source| source.contains("../") || source.contains("..\\"),
        run: |file| check(file, &PARENT),
    },
};

pub const TEST: Rule = Rule {
    code: "CPP105",
    name: "test-framework-include",
    explanation: include_str!("../../docs/rules/CPP105.md"),
    default: false,
    fix: Fix::None,
    check: Check::Cpp {
        applies: |path, source| {
            (source.contains("gtest/") || source.contains("gmock/")) && production(path)
        },
        run: |file| check(file, &TEST),
    },
};

pub const QISKIT: Rule = Rule {
    code: "QISKIT101",
    name: "quoted-qiskit-c-header",
    explanation: include_str!("../../docs/rules/QISKIT101.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Cpp {
        applies: |_, source| {
            source.contains("\"qiskit.h\"") || source.contains("\"qiskit/funcs_py.h\"")
        },
        run: |file| check(file, &QISKIT),
    },
};

fn production(path: &str) -> bool {
    [
        "include/",
        "src/",
        "bindings/",
        "mlir/include/",
        "mlir/lib/",
        "mlir/tools/",
    ]
    .iter()
    .any(|root| path.starts_with(root))
        && !path.split('/').any(|part| {
            matches!(
                part,
                "test" | "tests" | "unittests" | "unittest" | "testing"
            ) || part.starts_with("test_")
                || part.contains("_test.")
                || part.contains("_tests.")
        })
}

fn check(file: &CppFile, rule: &Rule) -> Vec<Finding> {
    let mut findings = Vec::new();
    for directive in nodes(&file.tree).filter(|n| n.kind() == "preproc_include") {
        let Some(path) = directive.child_by_field_name("path") else {
            continue;
        };
        let token = &file.source[path.byte_range()];
        // A Windows path such as ..\utils.h can look like an invalid C++ escape.
        let header = match path.kind() {
            "string_literal" => token.strip_prefix('"').and_then(|s| s.strip_suffix('"')),
            "system_lib_string" => token.strip_prefix('<').and_then(|s| s.strip_suffix('>')),
            _ => None,
        };
        let Some(header) = header else { continue };
        let (message, help, replacement) =
            if rule.code == PARENT.code && header.split(['/', '\\']).any(|s| s == "..") {
                (
                    "Include path traverses a parent directory",
                    "Use a configured include root and verify the resolved header",
                    None,
                )
            } else if rule.code == TEST.code
                && (header.starts_with("gtest/") || header.starts_with("gmock/"))
                && header != "gtest/gtest_prod.h"
            {
                (
                    "Production code includes a test framework",
                    "Move test helpers into the test target",
                    None,
                )
            } else if rule.code == QISKIT.code
                && !directive.has_error()
                && matches!(token, "\"qiskit.h\"" | "\"qiskit/funcs_py.h\"")
            {
                (
                    "Qiskit C API header uses quotes",
                    "Use angle brackets and include qiskit.h before the extension table",
                    Some(format!("<{header}>")),
                )
            } else {
                continue;
            };
        findings.push(Finding {
            code: rule.code,
            severity: Default::default(),
            primary: Span::new(file.path, file.source, path.byte_range()),
            related: None,
            message: message.into(),
            help: help.into(),
            replacement,
        });
    }
    findings
}
