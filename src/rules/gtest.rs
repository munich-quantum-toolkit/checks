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

use super::{Check, CppFile, Fix, Rule, includes};
use crate::diagnostic::Finding;
use regex::Regex;
use std::sync::LazyLock;

pub const COMPARISON: Rule = rule!(
    "CPP109",
    "gtest-comparison",
    Fix::Migration,
    Check::Cpp {
        applies: |path, source| includes::test_path(path) && candidate(source),
        run: comparisons,
    },
);

// Reject plain predicates before parsing a whole test suite. Leave ambiguous tokens to the parser.
fn candidate(source: &str) -> bool {
    static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"--|->|<[a-zA-Z0-9_:, ]+>\s*\(|R"|"[^"\\]*"|//|/\*|[()<>="'\\]"#).unwrap()
    });
    source
        .split("_TRUE")
        .skip(1)
        .filter_map(|s| s.trim_start().strip_prefix('('))
        .any(|body| {
            let mut depth = 0;
            for token in TOKENS.find_iter(body) {
                match token.as_str() {
                    ")" if depth == 0 => return false,
                    ")" => depth -= 1,
                    token if token.ends_with('(') => depth += 1,
                    "--" | "->" => {}
                    token if token.len() > 1 && token.starts_with('"') => {}
                    "=" | "<" | ">" if depth > 0 => {}
                    _ => return true,
                }
            }
            // The next _TRUE can occur inside an operand of this call.
            true
        })
}

fn comparisons(file: &CppFile) -> Vec<Finding> {
    let text = file.source.text;
    let root = file.tree.root_node();
    text.match_indices("_TRUE")
        .filter_map(|(at, suffix)| root.named_descendant_for_byte_range(at, at + suffix.len()))
        .filter_map(|name| comparison(file, name))
        .collect()
}

fn comparison(file: &CppFile, name: tree_sitter::Node) -> Option<Finding> {
    let text = file.source.text;
    let kind = text[name.byte_range()].strip_suffix("_TRUE")?;
    if !matches!(kind, "EXPECT" | "ASSERT") {
        return None;
    }
    let call = name.parent()?;
    if call.kind() != "call_expression" || call.has_error() || call.named_child_count() != 2 {
        return None;
    }
    let args = call.child_by_field_name("arguments")?;
    let expr = args.named_child(0)?;
    // Extra children can include comments that the replacement would drop.
    if args.named_child_count() != 1
        || expr.kind() != "binary_expression"
        || expr.named_child_count() != 2
    {
        return None;
    }
    let op = match expr.child_by_field_name("operator")?.kind() {
        "==" => "EQ",
        "!=" => "NE",
        "<" => "LT",
        "<=" => "LE",
        ">" => "GT",
        ">=" => "GE",
        _ => return None,
    };
    // A lambda body may contain another assertion with an overlapping edit.
    if super::subtree(expr).any(|n| n.kind() == "lambda_expression") {
        return None;
    }
    let left = &text[expr.child_by_field_name("left")?.byte_range()];
    let right = &text[expr.child_by_field_name("right")?.byte_range()];
    Some(Finding {
        code: COMPARISON.code,
        primary: file.source.span(call.byte_range()),
        message: format!("Use `{kind}_{op}` to show both operands on failure"),
        help: "Compare the values directly and verify the operands can bind to const references"
            .into(),
        replacement: Some(format!("{kind}_{op}({left}, {right})")),
        severity: Default::default(),
        related: None,
    })
}

#[test]
fn filter_skips_predicates_but_keeps_possible_comparisons() {
    assert!(!candidate(
        r#"ASSERT_TRUE(isa<Gate>(op)); EXPECT_TRUE(p->accepts(x == y)) << "unexpected";"#
    ));
    for statement in [
        "ASSERT_TRUE(box->size() == 3);",
        "EXPECT_TRUE(FLAG_TRUE != 0);",
        "EXPECT_TRUE(count-->0);",
        "ASSERT_TRUE(find(\";\")<limit);",
    ] {
        assert!(candidate(statement), "{statement}");
    }
}
