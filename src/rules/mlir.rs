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
use regex::Regex;
use std::sync::LazyLock;
use tree_sitter::Node;

const BINDINGS: &str = "bindings/mlir/.clang-tidy";
const DIALECTS: &str = "mlir/.clang-tidy";
const DECLARATION: &str =
    "# Mirror: mlir/.clang-tidy and bindings/mlir/.clang-tidy must stay identical.";

pub const MIRROR: Rule = Rule {
    code: "MLIR104",
    name: "clang-tidy-mirror",
    explanation: include_str!("../../docs/rules/MLIR104.md"),
    default: false,
    fix: Fix::None,
    check: Check::RelatedFiles {
        paths: &[BINDINGS, DIALECTS],
        run: |path, files| {
            let other = if path == BINDINGS { DIALECTS } else { BINDINGS };
            let source = &files[path];
            let mirror = files.get(other);
            let target = mirror.map_or("", String::as_str);
            if source == target
                || ![source.as_str(), target]
                    .iter()
                    .any(|s| s.lines().next() == Some(DECLARATION))
            {
                return vec![];
            }
            let start: usize = source
                .split_inclusive('\n')
                .zip(target.split_inclusive('\n'))
                .take_while(|(a, b)| a == b)
                .map(|(line, _)| line.len())
                .sum();
            let span = |name: &str, text: &str| {
                Span::new(
                    name,
                    text,
                    start..start + text[start..].lines().next().unwrap_or("").len(),
                )
            };
            vec![Finding {
                code: MIRROR.code,
                severity: Default::default(),
                primary: span(path, source),
                related: mirror.map(|s| span(other, s)),
                message: if mirror.is_some() {
                    format!("MLIR clang-tidy policy differs from `{other}`")
                } else {
                    format!("Missing declared clang-tidy mirror `{other}`")
                },
                help: "Review both MLIR policies and keep the declared copies identical".into(),
                replacement: None,
            }]
        },
    },
};

pub const VERIFY: Rule = Rule {
    code: "MLIR101",
    name: "redundant-parse-verification",
    explanation: include_str!("../../docs/rules/MLIR101.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Cpp {
        applies: |_, source| {
            static PAIR: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(concat!(
                    // The preceding initializer must end in a context address or getter.
                    r"(?:&\w+|\.get\(\))[\s\\]*\)[\s\\]*;[\s\\]*",
                    r"ASSERT_TRUE\s*\(\s*\w+\s*\)\s*;\s*",
                    r"(?:ASSERT|EXPECT)_TRUE\s*\([\w:(\s]*\bverify\s*\(",
                ))
                .unwrap()
            });
            source.contains("parseSourceString<") && PAIR.is_match(source)
        },
        run: |file| {
            nodes(&file.tree)
                .filter(|n| n.kind() == "expression_statement")
                .filter_map(|n| redundant(file, n))
                .collect()
        },
    },
};

fn redundant(file: &CppFile, statement: Node) -> Option<Finding> {
    let source = file.source.text;
    let text = |node: Node| &source[node.byte_range()];
    if !text(statement).contains("verify") || statement.parent()?.kind() != "compound_statement" {
        return None;
    }
    let guard = statement.prev_sibling()?;
    let decl = guard.prev_sibling()?;
    if guard.kind() != "expression_statement"
        || decl.kind() != "declaration"
        || [decl, guard, statement].iter().any(|n| n.has_error())
        || text(decl.child_by_field_name("type")?) != "auto"
        || decl.named_child_count() != 2
    {
        return None;
    }
    let init = decl.child_by_field_name("declarator")?;
    let name = init.child_by_field_name("declarator")?;
    let call = init.child_by_field_name("value")?;
    let function = call.child_by_field_name("function")?;
    let args = call.child_by_field_name("arguments")?;
    let parser = text(function);
    if name.kind() != "identifier"
        || !matches!(
            parser.strip_prefix("mlir::").unwrap_or(parser),
            "parseSourceString<ModuleOp>" | "parseSourceString<mlir::ModuleOp>"
        )
        || !(parser.contains("mlir::")
            || source.contains("mlir/Parser/Parser.h")
            || source.contains("using namespace mlir;"))
        || args.named_child_count() != 2
    {
        return None;
    }
    // A ParserConfig argument can turn verification off.
    static CONTEXT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:&[a-zA-Z_]\w*|(?i:\w*(?:context|ctx)_?)\.get\(\))$").unwrap()
    });
    if !CONTEXT.is_match(text(args.named_child(1)?)) {
        return None;
    }
    let name = text(name);
    let compact = |node| text(node).split_ascii_whitespace().collect::<String>();
    if compact(guard) != format!("ASSERT_TRUE({name});") {
        return None;
    }
    let assertion = compact(statement);
    let inner = assertion
        .strip_prefix("ASSERT_TRUE(")
        .or_else(|| assertion.strip_prefix("EXPECT_TRUE("))?
        .strip_suffix(");")?;
    let check = inner
        .strip_prefix("succeeded(")
        .or_else(|| inner.strip_prefix("mlir::succeeded("))
        .or_else(|| inner.strip_prefix("llvm::succeeded("))
        .and_then(|call| call.strip_suffix(')'))
        .or_else(|| inner.strip_suffix(".succeeded()"))?;
    if check.strip_prefix("mlir::").unwrap_or(check) != format!("verify(*{name})") {
        return None;
    }
    let line = source[..statement.start_byte()].rfind('\n')? + 1;
    let rest = &source[statement.end_byte()..];
    let end = rest
        .find('\n')
        .map_or(source.len(), |i| statement.end_byte() + i + 1);
    if !source[line..statement.start_byte()].trim().is_empty()
        || !source[statement.end_byte()..end].trim().is_empty()
    {
        return None;
    }
    Some(Finding {
        code: VERIFY.code,
        severity: Default::default(),
        primary: file.source.span(line..end),
        related: Some(file.source.span(function.byte_range())),
        message: format!("Default MLIR parsing already verified `{name}`"),
        help: "Keep the parse assertion and remove the immediate repeat verification".into(),
        replacement: Some(String::new()),
    })
}
