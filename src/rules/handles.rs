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
use crate::diagnostic::{Finding, Severity};
use regex::Regex;
use std::sync::LazyLock;
use tree_sitter::Node;

const HANDLES: &[&str] = &[
    "Value",
    "TypedValue",
    "BlockArgument",
    "OpResult",
    "ValueRange",
    "OperandRange",
    "ResultRange",
    "Operation",
    "Block",
    "Region",
    "ModuleOp",
];

pub const CONST: Rule = Rule {
    code: "MLIR102",
    name: "const-mlir-handle",
    explanation: include_str!("../../docs/rules/MLIR102.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Cpp {
        applies: |_, source| {
            static CANDIDATE: LazyLock<Regex> = LazyLock::new(|| {
                let handles = HANDLES.join("|");
                Regex::new(&format!(
                    r"(?-u)\bconst\b\s*(?:::)?\s*(?:mlir\s*::\s*)?(?:(?:{handles})\b|/)|\b(?:{handles})\s+const\b|\bTypedValue\b|\*/\s*const\b"
                )).unwrap()
            });
            source.contains("mlir") && source.contains("const") && CANDIDATE.is_match(source)
        },
        run: |file| {
            nodes(&file.tree)
                .filter(|n| {
                    n.kind() == "type_qualifier" && &file.source.text[n.byte_range()] == "const"
                })
                .filter_map(|qualifier| qualifier_finding(file, qualifier))
                .collect()
        },
    },
};

pub const MODULE: Rule = Rule {
    code: "MLIR103",
    name: "module-handle-name",
    explanation: include_str!("../../docs/rules/MLIR103.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Cpp {
        applies: |_, source| {
            static NAME: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(r"(?-u)\bModuleOp\b(?:\s|const\b|[&*])*(?:module\b|/)").unwrap()
            });
            source.contains("mlir")
                && source.contains("ModuleOp")
                && source.contains("module")
                && NAME.is_match(source)
        },
        run: |file| {
            // Macro expansion and Doxygen references can depend on the old spelling.
            static INDIRECT: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(concat!(
                    r"#\s*define\b[^\n]*(?:\(|\bmodule(?:Op)?\b)|\\\r?\n",
                    r"|[@\\](?:[apc]|param\b[^\n]*)\s+module\b",
                ))
                .unwrap()
            });
            let indirect = INDIRECT.is_match(file.source.text);
            nodes(&file.tree)
                .filter(|n| {
                    n.kind() == "identifier" && &file.source.text[n.byte_range()] == "module"
                })
                .filter_map(|name| module_finding(file, name, indirect))
                .collect()
        },
    },
};

fn imported(file: &CppFile, mut node: Node, name: &str) -> bool {
    let text = |n: Node| &file.source.text[n.byte_range()];
    let imports = |n: Node| {
        if n.kind() != "using_declaration" {
            return false;
        }
        let Some(statement) = text(n)
            .strip_prefix("using")
            .and_then(|s| s.strip_suffix(';'))
        else {
            return false;
        };
        let target = statement.trim().trim_start_matches("::");
        matches!(target, "namespace mlir" | "namespace ::mlir")
            || target.strip_prefix("mlir::") == Some(name)
    };
    while let Some(parent) = node.parent() {
        if parent.kind() == "namespace_definition"
            && let Some(id) = parent.child_by_field_name("name")
            && text(id).split("::").next() == Some("mlir")
        {
            return true;
        }
        if parent.kind() == "template_declaration"
            && let Some(params) = parent.child_by_field_name("parameters")
            && params
                .named_children(&mut params.walk())
                .any(|p| p.named_child(0).is_some_and(|id| text(id) == name))
        {
            return false;
        }
        if matches!(
            parent.kind(),
            "translation_unit" | "declaration_list" | "compound_statement"
        ) {
            while let Some(prev) = node.prev_named_sibling() {
                node = prev;
                let id = match prev.kind() {
                    "alias_declaration" | "struct_specifier" | "class_specifier"
                    | "enum_specifier" => prev.child_by_field_name("name"),
                    "type_definition" => prev.child_by_field_name("declarator"),
                    "using_declaration" if !imports(prev) => prev
                        .named_child(0)
                        .and_then(|id| id.child_by_field_name("name")),
                    _ => None,
                };
                if id.is_some_and(|id| text(id) == name) {
                    return false;
                }
                // An unnamed namespace implicitly imports its members into the enclosing scope.
                if imports(prev)
                    || (prev.kind() == "namespace_definition"
                        && prev.child_by_field_name("name").is_none()
                        && prev
                            .child_by_field_name("body")
                            .is_some_and(|body| body.named_children(&mut body.walk()).any(imports)))
                {
                    return true;
                }
            }
        }
        node = parent;
    }
    false
}

fn handle<'a>(file: &CppFile<'a>, decl: Node) -> Option<&'a str> {
    let mut ty = decl.child_by_field_name("type")?;
    let qualified = ty.kind() == "qualified_identifier";
    if qualified {
        if file.source.text[ty.byte_range()].starts_with("::") {
            ty = ty.child_by_field_name("name")?;
        }
        if &file.source.text[ty.child_by_field_name("scope")?.byte_range()] != "mlir" {
            return None;
        }
        ty = ty.child_by_field_name("name")?;
    }
    if ty.kind() == "template_type" {
        ty = ty.child_by_field_name("name")?;
    }
    let name = &file.source.text[ty.byte_range()];
    (HANDLES.contains(&name) && (qualified || imported(file, decl, name))).then_some(name)
}

fn qualifier_finding(file: &CppFile, qualifier: Node) -> Option<Finding> {
    let decl = qualifier.parent()?;
    if !matches!(
        decl.kind(),
        "declaration"
            | "field_declaration"
            | "parameter_declaration"
            | "optional_parameter_declaration"
            | "for_range_loop"
            | "function_definition"
    ) {
        return None;
    }
    let ty = handle(file, decl)?;
    let mut span = qualifier.byte_range();
    let mut replacement = None;
    // Removing const can affect overload resolution. Only offer ordinary initialized local copies.
    if !matches!(ty, "Operation" | "Block" | "Region")
        && !decl.has_error()
        && decl.parent()?.kind() == "compound_statement"
        && decl.kind() == "declaration"
        && decl.named_child_count() == 3
        && let Some(init) = decl.child_by_field_name("declarator")
        && init.kind() == "init_declarator"
        && init.child_by_field_name("declarator")?.kind() == "identifier"
        && file.source.text[span.end..].starts_with([' ', '\t'])
    {
        span.end = file.source.text.len()
            - file.source.text[span.end..]
                .trim_start_matches([' ', '\t'])
                .len();
        replacement = Some(String::new());
    }
    Some(Finding {
        code: CONST.code,
        severity: Default::default(),
        primary: file.source.span(span),
        related: None,
        message: format!("Explicit `mlir::{ty}` handle is const-qualified"),
        help: "Use an unqualified handle. Review pointer and reference semantics".into(),
        replacement,
    })
}

fn module_finding(file: &CppFile, name: Node, indirect: bool) -> Option<Finding> {
    let mut declarator = name;
    let mut parent = name.parent()?;
    while matches!(
        parent.kind(),
        "init_declarator" | "reference_declarator" | "pointer_declarator"
    ) {
        if parent.named_child(0)? != declarator {
            return None;
        }
        declarator = parent;
        parent = parent.parent()?;
    }
    if parent.child_by_field_name("declarator")? != declarator
        || handle(file, parent)? != "ModuleOp"
    {
        return None;
    }
    let (span, replacement) = if !indirect && let Some((span, edit)) = rename_parameter(file, name)
    {
        (span, Some(edit))
    } else {
        (name.byte_range(), None)
    };
    Some(Finding {
        code: MODULE.code,
        severity: Severity::Warning,
        primary: file.source.span(span),
        related: None,
        message: "An MLIR ModuleOp handle is named `module`".into(),
        help: "Rename the handle and its uses to `moduleOp`".into(),
        replacement,
    })
}

fn rename_parameter(file: &CppFile, name: Node) -> Option<(std::ops::Range<usize>, String)> {
    let decl = name.parent()?;
    if decl.kind() != "parameter_declaration" {
        return None;
    }
    let params = decl.parent()?;
    let owner = params.parent()?.parent()?;
    if !matches!(owner.kind(), "function_definition" | "lambda_expression") || owner.has_error() {
        return None;
    }
    let body = owner.child_by_field_name("body")?;
    let source = file.source.text;
    static MACRO: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"#|\b[A-Z_][A-Z_0-9]*\s*\(").unwrap());
    if MACRO.is_match(&source[owner.byte_range()]) {
        return None;
    }
    let mut end = name.start_byte();
    let mut edit = String::new();
    for token in super::subtree(owner).filter(|n| n.child_count() == 0) {
        let text = &source[token.byte_range()];
        // Keep this single replacement disjoint from comment and handle edits.
        if text == "moduleOp"
            || token.kind() == "comment"
            || (token.start_byte() > name.end_byte() && HANDLES.contains(&text))
        {
            return None;
        }
        if text != "module" {
            continue;
        }
        if token != name && !direct_use(token, body) {
            return None;
        }
        edit.push_str(&source[end..token.start_byte()]);
        edit.push_str("moduleOp");
        end = token.end_byte();
    }
    Some((name.start_byte()..end, edit))
}

fn direct_use(node: Node, body: Node) -> bool {
    if node.kind() != "identifier" || node.start_byte() < body.start_byte() {
        return false;
    }
    let Some(parent) = node
        .parent()
        .filter(|n| matches!(n.kind(), "field_expression" | "argument_list"))
    else {
        return false;
    };
    !std::iter::successors(Some(parent), |n| n.parent())
        .take_while(|n| *n != body)
        .any(|n| {
            matches!(
                n.kind(),
                "lambda_expression"
                    | "function_definition"
                    | "struct_specifier"
                    | "class_specifier"
            )
        })
}
