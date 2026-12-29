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
use crate::rules::{
    Analysis, numeric_version,
    package::{PATH, Pin, meets_minimum, pin, release_line, specifier},
    unquote,
};
use anyhow::{Context, Result, ensure};
use std::ops::Range;
use tree_sitter::Node;

const MINIMUM: &str = "1.1.0";

pub const DEPENDENCY: Rule = rule!(
    "NOX102",
    "mqt-nox-script-dependency",
    Fix::Migration,
    Check::Script(check_dependency),
);

pub const VERSIONS: Rule = rule!(
    "NOX104",
    "mqt-nox-dev-version",
    Fix::Migration,
    Check::Configured {
        primary: &[PATH],
        configs: &["noxfile.py"],
        run: development,
    },
);

pub(super) struct Script {
    import: Range<usize>,
    header: Range<usize>,
    requirements: Vec<(String, Range<usize>)>,
}

impl NoxFile<'_> {
    fn script(&self) -> Result<Option<&Script>> {
        Ok(crate::cached(&self.script, || parse_script(self))?.as_ref())
    }
}

fn development(inputs: &Analysis) -> Result<Vec<Finding>> {
    let project = inputs.project()?;
    let Some((_, dev)) = project.group("dev") else {
        return Ok(vec![]);
    };
    let source = project.doc.raw();
    if let Some(pin) = pin(dev, "mqt-nox")
        && let Some(file) = inputs.nox()?
        && let Some(script) = file.script()?
        && let [(spec, range)] = script.requirements.as_slice()
        && let Some(line) = release_line(spec)
    {
        // Compare with the script's migration target so either fix can run first.
        let floor = format!("~={MINIMUM}");
        let (line, spec) = if meets_minimum(spec, MINIMUM) {
            (line, spec.as_str())
        } else {
            (release_line(&floor).unwrap(), floor.as_str())
        };
        if pin.line != line {
            let target = Pin {
                line,
                spec,
                range: range.clone(),
            };
            return Ok(vec![version_mismatch(source, file, pin, target)]);
        }
    }
    Ok(dev
        .iter()
        .filter_map(|value| {
            let spec = specifier(value.as_str()?, "mqt-nox")?;
            minimum(&VERSIONS, PATH, source, spec, value.span()?)
        })
        .collect())
}

fn version_mismatch(source: &str, file: &NoxFile, dev: Pin, script: Pin) -> Finding {
    let (primary, replacement) = match source[dev.range.clone()].find(dev.spec) {
        Some(i) => {
            let start = dev.range.start + i;
            (start..start + dev.spec.len(), upgrade(&dev, &script))
        }
        None => (dev.range, None),
    };
    Finding {
        code: VERSIONS.code,
        severity: Default::default(),
        message: format!(
            "The dev group targets mqt-nox {}, expected {} for the script and shared minimum",
            dev.line, script.line
        ),
        primary: Span::new(PATH, source, primary),
        related: Some(Span::new("noxfile.py", file.source, script.range)),
        help: "Choose a common mqt-nox line, then refresh the uv lockfile".into(),
        replacement,
    }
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

fn minimum(
    rule: &Rule,
    path: &str,
    source: &str,
    spec: &str,
    range: Range<usize>,
) -> Option<Finding> {
    let bounds = spec.split(';').next()?.trim();
    let bounds = if bounds.starts_with('[') {
        bounds.split_once(']')?.1.trim()
    } else {
        bounds
    };
    if meets_minimum(bounds, MINIMUM) {
        return None;
    }
    let raw = &source[range.clone()];
    let replacement = unquote(raw)
        .filter(|s| specifier(s, "mqt-nox") == Some(spec))
        .and_then(|s| {
            let next = if spec.is_empty()
                || spec
                    .strip_prefix(">=")
                    .and_then(|v| numeric_version(v.trim()))
                    .is_some()
            {
                format!(">={MINIMUM}")
            } else if spec.starts_with("~=")
                && release_line(spec)?.split('.').next() == MINIMUM.split('.').next()
            {
                format!("~={MINIMUM}")
            } else {
                return None;
            };
            let at = s.trim_end().len() - spec.len() + 1;
            Some(format!("{}{next}{}", &raw[..at], &raw[at + spec.len()..]))
        });
    Some(Finding {
        code: rule.code,
        severity: Default::default(),
        message: format!("Require mqt-nox {MINIMUM} or newer"),
        primary: Span::new(path, source, range),
        related: None,
        help: format!(
            "Use `mqt-nox~={MINIMUM}` or a newer release line and refresh your environment"
        ),
        replacement,
    })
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
        return Ok(script
            .requirements
            .iter()
            .filter_map(|(spec, range)| {
                minimum(&DEPENDENCY, "noxfile.py", file.source, spec, range.clone())
            })
            .collect());
    }
    Ok(vec![Finding {
        code: DEPENDENCY.code,
        severity: Default::default(),
        message: "Nox imports mqt.nox without declaring mqt-nox in script dependencies".into(),
        primary: Span::new("noxfile.py", file.source, script.import.clone()),
        related: Some(Span::new("noxfile.py", file.source, script.header.clone())),
        help: format!("Add `mqt-nox~={MINIMUM}` to the inline dependencies"),
        replacement: None,
    }])
}
