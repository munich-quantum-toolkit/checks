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
use crate::diagnostic::Finding;
use tree_sitter::Node;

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

pub const ORDER: Rule = Rule {
    code: "QISKIT105",
    name: "qiskit-function-table-order",
    explanation: include_str!("../../docs/rules/QISKIT105.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Cpp {
        applies: |_, s| {
            s.split_once("<qiskit/funcs")
                .is_some_and(|(_, tail)| tail.contains("<qiskit.h>"))
        },
        run: order,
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

fn directives<'a>(file: &'a CppFile) -> impl Iterator<Item = (Node<'a>, Node<'a>)> {
    nodes(&file.tree)
        .filter(|n| n.kind() == "preproc_include")
        .filter_map(|n| Some((n, n.child_by_field_name("path")?)))
}

fn check(file: &CppFile, rule: &Rule) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (directive, path) in directives(file) {
        let token = &file.source.text[path.byte_range()];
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
            primary: file.source.span(path.byte_range()),
            related: None,
            message: message.into(),
            help: help.into(),
            replacement,
        });
    }
    findings
}

fn order(file: &CppFile) -> Vec<Finding> {
    let source = file.source.text;
    let mut headers = directives(file).filter(|(_, path)| {
        matches!(
            &source[path.byte_range()],
            "<qiskit.h>" | "<qiskit/funcs_py.h>" | "<qiskit/funcs.h>"
        )
    });
    let (Some((first, table)), Some((second, api)), None) =
        (headers.next(), headers.next(), headers.next())
    else {
        return Vec::new();
    };
    if &source[api.byte_range()] != "<qiskit.h>"
        || &source[table.byte_range()] == "<qiskit.h>"
        || first.parent() != second.parent()
    {
        return Vec::new();
    }
    // Move whole directives with their trailing line comments. Leave separated
    // includes and comments controlling other tools for manual review.
    let simple = |n: Node| {
        let line = &source[n.byte_range()];
        !n.has_error()
            && line.lines().count() == 1
            && !line.contains("/*")
            && !line.contains("NOLINT")
            && !line.contains("IWYU")
    };
    let swap = first.end_byte() == second.start_byte()
        && first.start_position().column == 0
        && !source[..first.start_byte()]
            .lines()
            .next_back()
            .is_some_and(|s| s.contains("NOLINTNEXTLINE"))
        && simple(first)
        && simple(second);
    let primary = if swap {
        first.start_byte()..second.end_byte()
    } else {
        table.byte_range()
    };
    vec![Finding {
        code: ORDER.code,
        severity: Default::default(),
        primary: file.source.span(primary),
        related: (!swap).then(|| file.source.span(api.byte_range())),
        message: "Qiskit function table precedes its API declarations".into(),
        help: "Include `<qiskit.h>` before the function table in the same branch".into(),
        replacement: swap.then(|| {
            format!(
                "{}{}",
                &source[second.byte_range()],
                &source[first.byte_range()]
            )
        }),
    }]
}
