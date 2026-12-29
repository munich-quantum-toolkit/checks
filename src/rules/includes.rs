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

use super::{Check, CppFile, Fix, Rule, cpp::splice, nodes_at};
use crate::diagnostic::Violation;
use tree_sitter::Node;

pub const PARENT: Rule = rule!(
    "CPP104",
    "parent-relative-include",
    Fix::None,
    Check::Cpp {
        input_end: |_, source| (source.contains("../") || source.contains("..\\"))
            .then(|| preamble_end(source).unwrap_or(source.len())),
        run: |file| check(file, &PARENT),
    },
);

pub const TEST: Rule = rule!(
    "CPP105",
    "test-framework-include",
    Fix::None,
    Check::Cpp {
        input_end: |path, source| {
            ((source.contains("gtest/") || source.contains("gmock/")) && production(path))
                .then(|| preamble_end(source).unwrap_or(source.len()))
        },
        run: |file| check(file, &TEST),
    },
);

pub const QISKIT: Rule = rule!(
    "QISKIT101",
    "quoted-qiskit-c-header",
    Fix::Migration,
    Check::Cpp {
        input_end: |_, source| {
            (source.contains("\"qiskit.h\"") || source.contains("\"qiskit/funcs_py.h\""))
                .then_some(source.len())
        },
        run: |file| check(file, &QISKIT),
    },
);

pub const ORDER: Rule = rule!(
    "QISKIT105",
    "qiskit-function-table-order",
    Fix::Migration,
    Check::Cpp {
        input_end: |_, s| {
            (s.contains("<qiskit")
                && s.split_once("<qiskit/funcs")
                    .is_some_and(|(_, tail)| tail.contains("<qiskit.h>")))
            .then_some(s.len())
        },
        run: order,
    },
);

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
        && !test_path(path)
}

pub(super) fn test_path(path: &str) -> bool {
    path.split('/').any(|part| {
        matches!(
            part,
            "test" | "tests" | "unittests" | "unittest" | "testing"
        ) || part.starts_with("test_")
            || part.contains("_test.")
            || part.contains("_tests.")
    })
}

/// Include diagnostics can stop at the last directive in a simple file header.
fn preamble_end(source: &str) -> Option<usize> {
    let last = source.rfind('#')?;
    let end = last + source[last..].find('\n')? + 1;
    let head = source[..end].trim_ascii_start();
    // Allow a leading license block.
    let head = head
        .strip_prefix("/*")
        .and_then(|s| s.split_once("*/"))
        .map_or(head, |(_, tail)| tail);
    head.lines()
        .map(str::trim_ascii)
        .all(|line| {
            !splice(line)
                && !line.contains("/*")
                && (line.is_empty()
                    || line.starts_with("//")
                    || line.starts_with("#include ")
                    || line == "#pragma once")
        })
        .then_some(end)
}

fn directives<'a>(file: &'a CppFile) -> impl Iterator<Item = (Node<'a>, Node<'a>)> {
    nodes_at(&file.tree, file.source.text, "#")
        .filter(|(at, n)| n.start_byte() == *at && n.kind() == "preproc_include")
        .filter_map(|(_, n)| Some((n, n.child_by_field_name("path")?)))
}

/// Recover an omitted line break or trailing spaces when the include itself parsed cleanly.
fn directive_text<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    let unfinished = std::iter::successors(node.parent(), |n| n.parent()).any(|n| {
        n.is_error()
            || n.kind().starts_with("preproc_")
                && n.children(&mut n.walk()).any(|child| child.is_missing())
    });
    let start = node.start_byte() - node.start_position().column;
    if unfinished || source[..start].lines().next_back().is_some_and(splice) {
        return None;
    }
    if !node.has_error() {
        return Some(&source[node.byte_range()]);
    }
    let tail = source[node.end_byte()..]
        .split_inclusive('\n')
        .next()
        .unwrap_or_default();
    (tail.trim_ascii().is_empty()
        && node
            .children(&mut node.walk())
            .all(|child| !child.has_error()))
    .then(|| &source[node.start_byte()..node.end_byte() + tail.len()])
}

fn check(file: &CppFile, rule: &Rule) -> Vec<Violation> {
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
                && matches!(token, "\"qiskit.h\"" | "\"qiskit/funcs_py.h\"")
                && directive_text(directive, file.source.text).is_some()
            {
                (
                    "Qiskit C API header uses quotes",
                    "Use angle brackets and include qiskit.h before the extension table",
                    Some(format!("<{header}>")),
                )
            } else {
                continue;
            };
        findings.push(Violation {
            primary: file.source.span(path.byte_range()),
            related: None,
            message: message.into(),
            help: help.into(),
            replacement,
        });
    }
    findings
}

fn order(file: &CppFile) -> Vec<Violation> {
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
        let line = directive_text(n, source)?;
        (line.lines().count() == 1
            && !splice(line)
            && !line.contains("/*")
            && !line.contains("NOLINT")
            && !line.contains("IWYU"))
        .then_some(line)
    };
    let previous = source[..first.start_byte()].lines().next_back();
    let (primary, related, replacement) = if let (Some(left), Some(right)) =
        (simple(first), simple(second))
        && first.start_byte() + left.len() == second.start_byte()
        && first.start_position().column == 0
        && !previous.is_some_and(|s| s.contains("NOLINTNEXTLINE"))
    {
        let range = first.start_byte()..second.start_byte() + right.len();
        let swapped = if right.ends_with('\n') {
            format!("{right}{left}")
        } else {
            let (body, newline) = left.split_at(left.trim_end_matches(['\r', '\n']).len());
            format!("{right}{newline}{body}")
        };
        (range, None, Some(swapped))
    } else {
        (
            table.byte_range(),
            Some(file.source.span(api.byte_range())),
            None,
        )
    };
    vec![Violation {
        primary: file.source.span(primary),
        related,
        message: "Qiskit function table precedes its API declarations".into(),
        help: "Include `<qiskit.h>` before the function table in the same branch".into(),
        replacement,
    }]
}
