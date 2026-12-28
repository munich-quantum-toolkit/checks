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

use super::{Check, Finding, Fix, NoxFile, Project, Rule, Span};
use crate::rules::package::{PATH, Pin, pin, release_line, specifier};
use anyhow::{Context, Result, ensure};
use std::ops::Range;
use tree_sitter::Node;

pub const DEPENDENCY: Rule = Rule {
    code: "NOX102",
    name: "missing-mqt-nox-dependency",
    explanation: include_str!("../../../docs/rules/NOX102.md"),
    default: false,
    fix: Fix::None,
    check: Check::Script(check_dependency),
};

pub const VERSIONS: Rule = Rule {
    code: "NOX104",
    name: "incompatible-mqt-nox-lines",
    explanation: include_str!("../../../docs/rules/NOX104.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::NoxProject(|project, file| {
        let pin = file.script()?.and_then(Script::pin);
        Ok(pin
            .and_then(|script| version_mismatch(project, file, script))
            .into_iter()
            .collect())
    }),
};

pub const GROUPS: Rule = Rule {
    code: "NOX105",
    name: "unsupported-test-groups",
    explanation: include_str!("../../../docs/rules/NOX105.md"),
    default: false,
    fix: Fix::None,
    check: Check::Script(check_test_groups),
};

pub(super) struct Script {
    import: Range<usize>,
    header: Range<usize>,
    requirements: Vec<(String, Range<usize>)>,
}

impl NoxFile<'_> {
    fn script(&self) -> Result<Option<&Script>> {
        if let Some(script) = self.script.get() {
            return Ok(script.as_ref());
        }
        let script = parse_script(self)?;
        Ok(self.script.get_or_init(|| script).as_ref())
    }
}

impl Script {
    fn pin(&self) -> Option<Pin<'_>> {
        let [(spec, range)] = self.requirements.as_slice() else {
            return None;
        };
        Some(Pin {
            line: release_line(spec)?,
            spec,
            range: range.clone(),
        })
    }
}

fn version_mismatch(project: &Project, file: &NoxFile, script: Pin) -> Option<Finding> {
    let dev = pin(project.group("dev"), "mqt-nox")?;
    if script.line == dev.line {
        return None;
    }
    let source = project.doc.raw();
    let (primary, replacement) = match source[dev.range.clone()].find(dev.spec) {
        Some(i) => {
            let start = dev.range.start + i;
            (start..start + dev.spec.len(), upgrade(&dev, &script))
        }
        None => (dev.range, None),
    };
    Some(Finding {
        code: VERSIONS.code,
        severity: Default::default(),
        message: format!(
            "The dev group requires mqt-nox {} but noxfile.py requires {}",
            dev.line, script.line
        ),
        primary: Span::new(PATH, source, primary),
        related: Some(Span::new("noxfile.py", file.source, script.range)),
        help: "Choose a common mqt-nox line, then refresh the uv lockfile".into(),
        replacement,
    })
}

fn upgrade(dev: &Pin, script: &Pin) -> Option<String> {
    let (a, old) = dev.line.split_once('.')?;
    let (b, new) = script.line.split_once('.')?;
    (a == b
        && old.parse::<u64>().ok()? < new.parse::<u64>().ok()?
        && [dev.spec, script.spec]
            .iter()
            .all(|s| s.starts_with("~=") && !s.contains(char::is_whitespace)))
    .then(|| script.spec.to_owned())
}

fn check_test_groups(file: &NoxFile) -> Result<Vec<Finding>> {
    let Some(pin) = file.script()?.and_then(Script::pin) else {
        return Ok(vec![]);
    };
    if pin.line != "1.0" {
        return Ok(vec![]);
    }
    let mut findings = Vec::new();
    for call in file.calls("mqt.nox.tests") {
        let Some(args) = call.child_by_field_name("arguments") else {
            continue;
        };
        for arg in args.named_children(&mut args.walk()) {
            if arg.kind() == "keyword_argument"
                && let Some(name) = arg.child_by_field_name("name")
                && &file.source[name.byte_range()] == "groups"
            {
                findings.push(Finding {
                    code: GROUPS.code,
                    severity: Default::default(),
                    message: "mqt.nox.tests in mqt-nox 1.0 does not accept `groups`".into(),
                    primary: Span::new("noxfile.py", file.source, name.byte_range()),
                    related: Some(Span::new("noxfile.py", file.source, pin.range.clone())),
                    help: "Use mqt-nox 1.1 or later for custom test groups".into(),
                    replacement: None,
                });
            }
        }
    }
    Ok(findings)
}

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

fn parse_script(file: &NoxFile) -> Result<Option<Script>> {
    #[derive(serde::Deserialize)]
    struct Metadata {
        #[serde(default)]
        dependencies: Vec<toml::Spanned<String>>,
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
        return Ok(None);
    };
    let script: Metadata =
        toml::from_str(&metadata).context("Invalid script metadata in noxfile.py")?;
    let mut requirements = vec![];
    for entry in script.dependencies {
        let Some(spec) = specifier(entry.get_ref(), "mqt-nox") else {
            continue;
        };
        // Restore the comment prefixes and original line endings stripped by PEP 723.
        let range = entry.span();
        let before = &metadata[..range.start];
        let offset: usize = source[header.start..]
            .split_inclusive('\n')
            .take(1 + before.matches('\n').count())
            .map(str::len)
            .sum();
        let start = header.start + offset + 2 + before.rsplit('\n').next().unwrap().len();
        let location = start..start + range.len();
        let related = if source.get(location.clone()) == Some(&metadata[range]) {
            location
        } else {
            header.clone()
        };
        requirements.push((spec.to_owned(), related));
    }
    Ok(Some(Script {
        import: range,
        header,
        requirements,
    }))
}

fn check_dependency(file: &NoxFile) -> Result<Vec<Finding>> {
    let Some(script) = file.script()? else {
        return Ok(vec![]);
    };
    if !script.requirements.is_empty() {
        return Ok(vec![]);
    }
    Ok(vec![Finding {
        code: DEPENDENCY.code,
        severity: Default::default(),
        message: "Nox imports mqt.nox without declaring mqt-nox in script dependencies".into(),
        primary: Span::new("noxfile.py", file.source, script.import.clone()),
        related: Some(Span::new("noxfile.py", file.source, script.header.clone())),
        help: "Add a compatible mqt-nox requirement to the inline dependencies".into(),
        replacement: None,
    }])
}
