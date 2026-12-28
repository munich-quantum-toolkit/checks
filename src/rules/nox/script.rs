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

use super::{Check, Finding, Fix, NoxFile, Rule, Span};
use anyhow::{Context, Result, ensure};
use tree_sitter::Node;

pub const DEPENDENCY: Rule = Rule {
    code: "NOX102",
    name: "missing-mqt-nox-dependency",
    explanation: include_str!("../../../docs/rules/NOX102.md"),
    default: false,
    fix: Fix::None,
    check: Check::Script(check_dependency),
};

fn imports_mqt_nox(node: Node, source: &str) -> bool {
    if !matches!(node.kind(), "import_statement" | "import_from_statement") {
        return false;
    }
    let text = |item: Node| &source[item.byte_range()];
    let is_nox = |name: &str| {
        let mut parts = name.split('.').map(str::trim);
        parts.next() == Some("mqt") && parts.next() == Some("nox")
    };
    let from = node.child_by_field_name("module_name").map(text);
    from.is_some_and(is_nox)
        || node
            .children_by_field_name("name", &mut node.walk())
            .any(|item| {
                let name = text(item.child_by_field_name("name").unwrap_or(item));
                match from {
                    Some("mqt") => name == "nox",
                    None => is_nox(name),
                    _ => false,
                }
            })
}

fn check_dependency(file: &NoxFile) -> Result<Vec<Finding>> {
    #[derive(serde::Deserialize)]
    struct Script {
        #[serde(default)]
        dependencies: Vec<String>,
    }
    let source = file.source;
    let root = file.tree.root_node();
    let mut block = None;
    let mut import = None;
    for node in root.named_children(&mut root.walk()) {
        if import.is_none() && imports_mqt_nox(node, source) {
            import = Some(node.byte_range());
        }
        if node.kind() != "comment"
            || node.start_position().column != 0
            || source[node.byte_range()].trim_end_matches('\r') != "# /// script"
        {
            continue;
        }
        // PEP 723 uses the last closing marker in an uninterrupted comment block.
        let lines: Vec<_> = source[node.start_byte()..]
            .lines()
            .skip(1)
            .map_while(|line| {
                if line == "#" {
                    Some("")
                } else {
                    line.strip_prefix("# ")
                }
            })
            .collect();
        if let Some(end) = lines.iter().rposition(|line| *line == "///") {
            ensure!(block.is_none(), "Multiple script blocks in noxfile.py");
            block = Some((node.byte_range(), lines[..end].join("\n")));
        }
    }
    let (Some(range), Some((header, metadata))) = (import, block) else {
        return Ok(vec![]);
    };
    let script: Script =
        toml::from_str(&metadata).context("Invalid script metadata in noxfile.py")?;
    for requirement in script.dependencies {
        let name = crate::rules::package::distribution(&requirement);
        if crate::rules::package::canonical(name) == "mqt-nox" {
            return Ok(vec![]);
        }
    }
    Ok(vec![Finding {
        code: DEPENDENCY.code,
        severity: Default::default(),
        message: "Nox imports mqt.nox without declaring mqt-nox in script dependencies".into(),
        primary: Span::new("noxfile.py", source, range),
        related: Some(Span::new("noxfile.py", source, header)),
        help: "Add a compatible mqt-nox requirement to the inline dependencies".into(),
        replacement: None,
    }])
}
