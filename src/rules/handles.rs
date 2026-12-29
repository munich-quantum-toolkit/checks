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
use regex::Regex;
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};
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

pub const CONST: Rule = rule!(
    "MLIR102",
    "const-mlir-handle",
    Fix::Migration,
    Check::Cpp {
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
            let mut scopes = Scopes::default();
            file.nodes_at("const")
                .filter(|n| {
                    n.kind() == "type_qualifier" && &file.source.text[n.byte_range()] == "const"
                })
                .filter_map(|qualifier| qualifier_finding(file, qualifier, &mut scopes))
                .collect()
        },
    },
);

pub const MODULE: Rule = rule!(
    "MLIR103",
    "module-handle-name",
    Fix::Migration,
    Check::Cpp {
        applies: |_, source| {
            static NAME: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(r"(?-u)\bModuleOp\b(?:\s|const\b|[&*])*(?:mod(?:ule)?\b|/)").unwrap()
            });
            source.contains("mlir")
                && source.contains("ModuleOp")
                && source.contains("mod")
                && NAME.is_match(source)
        },
        run: |file| {
            // Macro expansion and Doxygen references can depend on the old spelling.
            static INDIRECT: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(concat!(
                    r"#\s*define\b[^\n]*(?:\(|\b(?:mod|module|moduleOp)\b)|\\\r?\n",
                    r"|[@\\](?:[apc]|param\b[^\n]*)\s+mod(?:ule)?\b",
                ))
                .unwrap()
            });
            let indirect = INDIRECT.is_match(file.source.text);
            let mut scopes = Scopes::default();
            file.nodes_at("mod")
                .filter(|n| {
                    n.kind() == "identifier"
                        && matches!(&file.source.text[n.byte_range()], "mod" | "module")
                })
                .filter_map(|name| module_finding(file, name, indirect, &mut scopes))
                .collect()
        },
    },
);

pub const PRESENT: Rule = rule!(
    "MLIR105",
    "llvm-present-cast",
    Fix::Migration,
    Check::Cpp {
        applies: |_, source| source.contains("cast_or_null") || source.contains("isa_and_nonnull"),
        run: |file| {
            let mut scopes = Scopes::default();
            file.nodes_at("cast_or_null")
                .chain(file.nodes_at("isa_and_nonnull"))
                .filter_map(|name| present(file, name, &mut scopes))
                .collect()
        },
    },
);

fn present<'a>(file: &CppFile<'a>, name: Node, scopes: &mut Scopes<'a>) -> Option<Finding> {
    let source = file.source.text;
    let old = &source[name.byte_range()];
    let new = match old {
        "isa_and_nonnull" => "isa_and_present",
        "dyn_cast_or_null" => "dyn_cast_if_present",
        "cast_or_null" => "cast_if_present",
        _ => return None,
    };
    let mut callee = name.parent()?;
    if name.kind() != "identifier" || callee.kind() != "template_function" {
        return None;
    }
    while callee.parent()?.kind() == "qualified_identifier" {
        callee = callee.parent()?;
    }
    let call = callee.parent()?;
    if call.kind() != "call_expression"
        || call.has_error()
        || call.child_by_field_name("function") != Some(callee)
    {
        return None;
    }
    match &source[callee.start_byte()..name.start_byte()] {
        "llvm::" | "::llvm::" | "mlir::" | "::mlir::" => (),
        "" if imported(file, name, old, scopes) && imported(file, name, new, scopes) => (),
        _ => return None,
    }
    Some(Finding {
        code: PRESENT.code,
        severity: Default::default(),
        message: format!("`{old}` forwards to `{new}`"),
        help: format!("Use `{new}` for values that can be absent"),
        primary: file.source.span(name.byte_range()),
        replacement: Some(new.into()),
        related: None,
    })
}

#[derive(Default)]
struct Visibility {
    declaration: Option<(usize, bool)>,
    namespace: Option<usize>,
}

#[derive(Default)]
struct Scopes<'a> {
    local: HashMap<(usize, &'a str), Visibility>,
    members: Option<HashSet<(&'a str, &'a str)>>,
}

fn declared_name(node: Node) -> Option<Node> {
    match node.kind() {
        "field_declaration" => declared_name(node.child_by_field_name("type")?),
        "template_declaration" => node
            .named_children(&mut node.walk())
            .find_map(declared_name),
        "alias_declaration" | "struct_specifier" | "class_specifier" | "enum_specifier" => {
            node.child_by_field_name("name")
        }
        "declaration" | "function_definition" => {
            let function = node.child_by_field_name("declarator")?;
            if function.kind() != "function_declarator" {
                return None;
            }
            function.child_by_field_name("declarator")
        }
        "type_definition" => node.child_by_field_name("declarator"),
        "using_declaration" => node.named_child(0)?.child_by_field_name("name"),
        _ => None,
    }
}

fn visibility(source: &str, scope: Node, name: &str) -> Visibility {
    let target = |n: Node| {
        if n.kind() != "using_declaration" {
            return "";
        }
        source[n.byte_range()]
            .strip_prefix("using")
            .and_then(|s| s.strip_suffix(';'))
            .unwrap_or("")
            .trim()
            .trim_start_matches("::")
    };
    let namespace = |t: &str| matches!(t, "namespace mlir" | "namespace ::mlir");
    let direct = |t: &str| t.strip_prefix("mlir::") == Some(name);
    let mut visible = Visibility::default();
    for child in scope.named_children(&mut scope.walk()) {
        let using = target(child);
        let is_mlir = direct(using);
        if is_mlir || declared_name(child).is_some_and(|n| &source[n.byte_range()] == name) {
            visible.declaration = Some((child.end_byte(), is_mlir));
            break;
        }
        // An unnamed namespace implicitly imports its members into the enclosing scope.
        if namespace(using)
            || (child.kind() == "namespace_definition"
                && child.child_by_field_name("name").is_none()
                && child.child_by_field_name("body").is_some_and(|body| {
                    body.named_children(&mut body.walk())
                        .map(target)
                        .any(|s| namespace(s) || direct(s))
                }))
        {
            visible.namespace.get_or_insert(child.end_byte());
        }
    }
    visible
}

fn member_types<'a>(file: &CppFile<'a>) -> HashSet<(&'a str, &'a str)> {
    let text = |n: Node| &file.source.text[n.byte_range()];
    nodes(&file.tree)
        .filter_map(|n| {
            let ty = declared_name(n)?;
            let body = n
                .parent()
                .filter(|p| p.kind() == "field_declaration_list")?;
            Some((text(body.parent()?.child_by_field_name("name")?), text(ty)))
        })
        .collect()
}

fn imported<'a>(
    file: &CppFile<'a>,
    mut node: Node,
    name: &'a str,
    scopes: &mut Scopes<'a>,
) -> bool {
    let text = |n: Node| &file.source.text[n.byte_range()];
    let mut via_namespace = false;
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
        if parent.kind() == "function_definition"
            && let Some(qualified) =
                std::iter::successors(parent.child_by_field_name("declarator"), |n| {
                    n.child_by_field_name("declarator")
                })
                .find(|n| n.kind() == "qualified_identifier")
        {
            // Out-of-line definitions have no class ancestor in the syntax tree.
            let members = scopes.members.get_or_insert_with(|| member_types(file));
            if text(qualified)
                .rsplit("::")
                .skip(1)
                .filter_map(|owner| owner.split('<').next())
                .any(|owner| members.contains(&(owner.trim(), name)))
            {
                return false;
            }
        }
        let class = parent.kind() == "field_declaration_list";
        if class
            || matches!(
                parent.kind(),
                "translation_unit" | "declaration_list" | "compound_statement"
            )
        {
            let visible = scopes
                .local
                .entry((parent.id(), name))
                .or_insert_with(|| visibility(file.source.text, parent, name));
            // Method bodies can see members declared later in the class.
            let at = if class {
                parent.end_byte()
            } else {
                node.start_byte()
            };
            if let Some((position, is_mlir)) = visible.declaration
                && position <= at
            {
                return is_mlir;
            }
            // A using-directive cannot override a declaration in an enclosing class or namespace.
            via_namespace |= visible.namespace.is_some_and(|p| p <= at);
        }
        node = parent;
    }
    via_namespace
}

fn handle<'a>(file: &CppFile<'a>, decl: Node, scopes: &mut Scopes<'a>) -> Option<&'a str> {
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
    (HANDLES.contains(&name) && (qualified || imported(file, decl, name, scopes))).then_some(name)
}

fn qualifier_finding<'a>(
    file: &CppFile<'a>,
    qualifier: Node,
    scopes: &mut Scopes<'a>,
) -> Option<Finding> {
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
    let ty = handle(file, decl, scopes)?;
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

fn module_finding<'a>(
    file: &CppFile<'a>,
    name: Node,
    indirect: bool,
    scopes: &mut Scopes<'a>,
) -> Option<Finding> {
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
        || handle(file, parent, scopes)? != "ModuleOp"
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
        severity: Default::default(),
        primary: file.source.span(span),
        related: None,
        message: format!(
            "An MLIR ModuleOp handle is named `{}`",
            &file.source.text[name.byte_range()]
        ),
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
    let original = &source[name.byte_range()];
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
        if text != original {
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
