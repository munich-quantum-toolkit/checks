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

use super::{Check, Fix, Project, Rule, package::PATH};
use crate::diagnostic::{Finding, Severity, Span};
use toml_edit::Item;

pub(super) const RUFF_CONFIGS: &[&str] = &[".ruff.toml", "ruff.toml", PATH];

pub const RUFF: Rule = Rule {
    code: "LINT101",
    name: "ruff-select-all",
    default: false,
    fix: Fix::Migration,
    explanation: include_str!("../../docs/rules/LINT101.md"),
    check: Check::Tool {
        configs: RUFF_CONFIGS,
        run: ruff,
    },
};

pub const TY: Rule = Rule {
    code: "LINT102",
    name: "ty-all-errors",
    default: false,
    fix: Fix::Migration,
    explanation: include_str!("../../docs/rules/LINT102.md"),
    check: Check::Tool {
        configs: &["ty.toml", PATH],
        run: ty,
    },
};

pub(super) fn config<'a>(project: &'a Project, path: &str, name: &str) -> Option<&'a Item> {
    if path == PATH {
        project.get(&["tool", name])
    } else {
        Some(project.doc.as_item())
    }
}

fn ruff(path: &str, project: &Project) -> Option<Finding> {
    let root = config(project, path, "ruff")?;
    if root.get("extend").is_some() {
        return None;
    }
    let lint = root.get("lint")?;
    let selectors = |name| lint.get(name)?.as_array();
    let source = project.doc.raw();
    if let Some(ignore) = ["ignore", "extend-ignore"]
        .into_iter()
        .filter_map(selectors)
        .flat_map(|list| list.iter())
        .find(|s| s.as_str() == Some("ALL"))
    {
        return Some(Finding {
            code: RUFF.code,
            severity: Severity::Warning,
            message: "Ruff ignores `ALL`, so only more specific selectors take effect".into(),
            primary: Span::new(path, source, ignore.span()?),
            help: "Review the blanket ignore before selecting `ALL`".into(),
            related: None,
            replacement: None,
        });
    }
    let mut lists = ["select", "extend-select"]
        .into_iter()
        .filter_map(selectors);
    if lists
        .clone()
        .flat_map(|list| list.iter())
        .any(|s| s.as_str() == Some("ALL"))
    {
        return None;
    }
    let list = lists.next()?;
    let mut range = list.span()?;
    // Keep specific selectors. They may override broader ignores.
    let replacement = if let Some(first) = list.get(0) {
        range = first.span()?;
        let prefix = source[..range.start].rsplit('\n').next()?;
        let sep = if prefix.trim().is_empty() {
            format!("{}{}", newline(source), prefix)
        } else {
            " ".into()
        };
        Some(format!("\"ALL\",{sep}{}", &source[range.clone()]))
    } else {
        None
    };
    Some(Finding {
        code: RUFF.code,
        severity: Severity::Warning,
        message: "Ruff selects a fixed list of rules".into(),
        primary: Span::new(path, source, range),
        related: None,
        help: "Include `ALL` and ignore individual rules or files as needed".into(),
        replacement,
    })
}

fn newline(source: &str) -> &str {
    if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn ty(path: &str, project: &Project) -> Option<Finding> {
    let root = config(project, path, "ty")?;
    let source = project.doc.raw();
    let rules = root.get("rules");
    let (range, replacement) = if let Some(all) = rules.and_then(|r| r.get("all")) {
        if all.as_str()? == "error" {
            return None;
        }
        (all.span()?, Some("\"error\"".into()))
    } else {
        let table = rules.unwrap_or(root).as_table_like()?;
        let start = if let Some(r) = rules {
            r.span()?.start
        } else {
            table
                .iter()
                .filter_map(|(_, item)| item.span())
                .map(|r| r.start)
                .min()?
        };
        let start = source[..start].rfind('\n').map_or(0, |p| p + 1);
        let line = source[start..].lines().next()?;
        let nl = newline(source);
        let name = if path == PATH {
            "tool.ty.rules"
        } else {
            "rules"
        };
        let replacement = if rules.is_some() {
            line.trim_start()
                .starts_with(&format!("[{name}]"))
                .then(|| format!("{line}{nl}all = \"error\""))
        } else {
            (line.starts_with('[') && root.is_table())
                .then(|| format!("[{name}]{nl}all = \"error\"{nl}{nl}{line}"))
        };
        (start..start + line.len(), replacement)
    };
    Some(Finding {
        code: TY.code,
        severity: Severity::Warning,
        message: "ty does not enable all rules as errors".into(),
        primary: Span::new(path, source, range),
        related: None,
        help: "Set `rules.all` to `\"error\"` and configure specific exceptions separately".into(),
        replacement,
    })
}
