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

use super::{Check, Fix, Project, Rule, package::PATH, setting_line};
use crate::diagnostic::{Finding, Span};
use std::ops::Range;

pub(super) mod namespace;

pub(super) const RUFF_CONFIGS: &[&str] = &[".ruff.toml", "ruff.toml", PATH];

pub const RUFF: Rule = rule!(
    "LINT101",
    "ruff-select-all",
    Fix::Migration,
    Check::Tool {
        configs: RUFF_CONFIGS,
        run: |path, project| ruff(path, project).into_iter().collect(),
    },
);

pub const TY: Rule = rule!(
    "LINT102",
    "ty-all-errors",
    Fix::Migration,
    Check::Tool {
        configs: &["ty.toml", PATH],
        run: |path, project| ty(path, project).into_iter().collect(),
    },
);

pub const DOCSTRINGS: Rule = rule!(
    "LINT103",
    "ruff-docstring-code-format",
    Fix::Migration,
    Check::Tool {
        configs: RUFF_CONFIGS,
        run: |path, project| docstrings(path, project).into_iter().collect(),
    },
);

pub const PREVIEW: Rule = rule!(
    "LINT104",
    "redundant-ruff-preview",
    Fix::Migration,
    Check::Tool {
        configs: RUFF_CONFIGS,
        run: preview,
    },
);

fn preview(path: &str, project: &Project) -> Vec<Finding> {
    let Some(root) = project.tool_config(path, "ruff") else {
        return vec![];
    };
    // A parent can set an independent formatter or linter mode.
    if root.get("extend").is_some() {
        return vec![];
    }
    let Some(global) = root.get("preview").filter(|item| item.is_bool()) else {
        return vec![];
    };
    let source = project.doc.raw();
    ["format", "lint"]
        .into_iter()
        .filter_map(|section| {
            let settings = root.get(section)?;
            let local = settings.get("preview")?;
            if local.as_bool() != global.as_bool() {
                return None;
            }
            let span = local.span()?;
            let line = settings
                .as_table()
                .and_then(|_| setting_line(source, &span, "preview"))
                .map(|line| {
                    // Preserve an unterminated last line when other migrations append a section.
                    if !source.ends_with('\n')
                        && let Some(prefix) = source[..line.start].strip_suffix('\n')
                    {
                        prefix.trim_end_matches('\r').len()
                            ..source[..line.end].trim_end_matches(['\r', '\n']).len()
                    } else {
                        line
                    }
                });
            Some(Finding {
                code: PREVIEW.code,
                severity: Default::default(),
                message: format!("`{section}.preview` repeats the global Ruff preview setting"),
                help: "Inherit `preview` so a global override affects both tools".into(),
                related: Some(Span::new(path, source, global.span()?)),
                replacement: line.as_ref().map(|_| String::new()),
                primary: Span::new(path, source, line.unwrap_or(span)),
            })
        })
        .collect()
}

fn docstrings(path: &str, project: &Project) -> Option<Finding> {
    let value = project
        .tool_config(path, "ruff")
        .and_then(|root| root.get("format")?.get("docstring-code-format"));
    let (range, replacement) = if let Some(value) = value {
        if value.as_bool() == Some(true) {
            return None;
        }
        (value.span()?, value.is_bool().then(|| "true".into()))
    } else {
        missing(
            path,
            project,
            "ruff",
            Some("format"),
            "docstring-code-format = true",
        )?
    };
    Some(Finding {
        code: DOCSTRINGS.code,
        severity: Default::default(),
        message: "Ruff does not explicitly format docstring examples".into(),
        primary: Span::new(path, project.doc.raw(), range),
        related: project_header(path, project, "ruff"),
        help: "Enable `format.docstring-code-format` and review `ruff format --diff`".into(),
        replacement,
    })
}

fn ruff(path: &str, project: &Project) -> Option<Finding> {
    let root = project.tool_config(path, "ruff");
    let lint = root.and_then(|r| r.get("lint"));
    let value = |name| {
        lint.and_then(|table| table.get(name))
            .or_else(|| root?.get(name))
    };
    let selectors = |name| value(name)?.as_array();
    let source = project.doc.raw();
    let ignores = || {
        ["ignore", "extend-ignore"]
            .into_iter()
            .filter_map(selectors)
            .flat_map(|list| list.iter())
    };
    if let Some(ignore) = ignores().find(|s| s.as_str() == Some("ALL")) {
        return Some(Finding {
            code: RUFF.code,
            severity: Default::default(),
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
    let inherited = root.is_some_and(|r| r.get("extend").is_some());
    let (range, replacement) = if let Some(list) = lists.next() {
        // Explicit selectors can opt into preview rules or override a convention or broad ignore.
        let keep = inherited
            || value("explicit-preview-rules").and_then(|v| v.as_bool()) == Some(true)
            || list.iter().filter_map(|v| v.as_str()).any(|code| {
                (code.starts_with('D') && code.len() > 1 && value("pydocstyle").is_some())
                    || ignores()
                        .filter_map(|v| v.as_str())
                        .any(|i| code.starts_with(i))
            });
        if list.iter().any(|v| !v.is_str()) {
            (list.span()?, None)
        } else if keep && let Some(first) = list.get(0) {
            let at = first.span()?.start;
            let prefix = source[..at].rsplit('\n').next()?;
            let sep = if prefix.trim().is_empty() {
                format!("{}{}", newline(source), prefix)
            } else {
                " ".into()
            };
            (at..at, Some(format!("\"ALL\",{sep}")))
        } else {
            (list.span()?, Some("[ \"ALL\" ]".into()))
        }
    } else if let Some(invalid) = value("select").or_else(|| value("extend-select")) {
        (invalid.span()?, None)
    } else {
        let setting = if inherited {
            "extend-select = [ \"ALL\" ]"
        } else {
            "select = [ \"ALL\" ]"
        };
        missing(path, project, "ruff", Some("lint"), setting)?
    };
    Some(Finding {
        code: RUFF.code,
        severity: Default::default(),
        message: "Ruff does not explicitly select `ALL`".into(),
        primary: Span::new(path, source, range),
        related: project_header(path, project, "ruff"),
        help: "Include `ALL` and ignore individual rules or files as needed".into(),
        replacement,
    })
}

pub(super) fn newline(source: &str) -> &str {
    if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn ty(path: &str, project: &Project) -> Option<Finding> {
    let source = project.doc.raw();
    let rules = project.tool_config(path, "ty").and_then(|r| r.get("rules"));
    let (range, replacement) = if let Some(all) = rules.and_then(|r| r.get("all")) {
        if all.as_str() == Some("error") {
            return None;
        }
        (all.span()?, all.as_str().map(|_| "\"error\"".into()))
    } else {
        missing(path, project, "ty", Some("rules"), "all = \"error\"")?
    };
    Some(Finding {
        code: TY.code,
        severity: Default::default(),
        message: "ty does not enable all rules as errors".into(),
        primary: Span::new(path, source, range),
        related: project_header(path, project, "ty"),
        help: "Set `rules.all` to `\"error\"` and configure specific exceptions separately".into(),
        replacement,
    })
}

pub(super) fn insert_key(
    source: &str,
    table: &toml_edit::Item,
    siblings: Option<&toml_edit::Item>,
    name: &str,
    setting: &str,
) -> (Range<usize>, Option<String>) {
    let range = table.span().unwrap_or_default();
    if !table
        .as_table()
        .is_some_and(|t| !t.is_dotted() && !t.is_implicit())
    {
        return (range, None);
    }
    // Insert in name order without rearranging existing keys or their comments.
    let previous = siblings.and_then(|item| {
        let (_, value) = item
            .as_table()?
            .iter()
            .take_while(|(k, v)| *k < name && v.is_str())
            .last()?;
        value.span()
    });
    after_line(
        source,
        previous.map_or(range.start, |span| span.end),
        setting,
    )
}

fn after_line(source: &str, start: usize, setting: &str) -> (Range<usize>, Option<String>) {
    let at = start + source[start..].lines().next().unwrap_or_default().len();
    (at..at, Some(format!("{}{setting}", newline(source))))
}

pub(super) fn missing(
    path: &str,
    project: &Project,
    tool: &str,
    section: Option<&str>,
    setting: &str,
) -> Option<(Range<usize>, Option<String>)> {
    let root = project.tool_config(path, tool);
    if root.is_none() {
        project_header(path, project, tool)?;
    }
    let source = project.doc.raw();
    let nl = newline(source);
    let target = match section {
        Some(name) => root.and_then(|r| r.get(name)),
        None if path == PATH => root,
        None => {
            let at = source
                .strip_prefix('\u{feff}')
                .map_or(0, |text| source.len() - text.len());
            return Some((at..at, Some(format!("{setting}{nl}"))));
        }
    };
    if let Some(item) = target {
        let table = item.as_table();
        let range = item.span()?;
        if table.is_none_or(|t| t.is_dotted()) {
            return Some((range, None));
        }
        if table.is_some_and(|t| !t.is_implicit()) {
            return Some(after_line(source, range.start, setting));
        }
    }
    if let Some(item) = root.or_else(|| project.get(&["tool"]))
        && !item.is_table()
    {
        return Some((item.span()?, None));
    }
    let name = if path == PATH {
        section.map_or_else(|| format!("tool.{tool}"), |s| format!("tool.{tool}.{s}"))
    } else {
        section?.to_owned()
    };
    // Insert before the next sibling so partial migrations use the same order as a combined fix.
    let ruff = match section {
        None => root,
        Some("format") => root.and_then(|table| table.get("lint")),
        _ => None,
    };
    let uv = || project.get(&["tool", "uv"]);
    let before = match (path, tool) {
        (PATH, "ruff") => ruff.or_else(|| project.get(&["tool", "ty"])).or_else(uv),
        (PATH, "ty") => root.or_else(uv),
        (PATH, _) => root,
        (_, "ruff") => ruff,
        _ => project.doc.as_table().iter().next().map(|(_, i)| i),
    };
    let start = before.and_then(|item| {
        let table = item.as_table()?;
        // A child header can precede its parent, e.g. [tool.ruff.lint.isort].
        table
            .iter()
            .filter_map(|(_, v)| v.as_table()?.span())
            .chain(table.span())
            .map(|r| source[..r.start].rfind('\n').map_or(0, |p| p + 1))
            .filter(|&p| source[p..].trim_start().starts_with('['))
            .min()
    });
    let config = format!("[{name}]{nl}{setting}");
    let at = start.unwrap_or(source.len());
    if tool == "ruff" && path != PATH && (at == 0 || source.ends_with('\n')) {
        return Some((at..at, Some(format!("{config}{nl}"))));
    }
    if start.is_some() && (at == 0 || (tool != "ruff" && root.is_some())) {
        return Some((at..at, Some(format!("{config}{nl}{nl}"))));
    }
    let at = source[..at].trim_end().len();
    if at == 0 {
        return Some((at..at, Some(format!("{config}{nl}"))));
    }
    // Append at the line boundary so removing the last setting cannot consume the insertion.
    let (at, text) = if source.ends_with('\n')
        && let Some(offset) = source[at..].find('\n')
    {
        (at + offset + 1, format!("{nl}{config}{nl}"))
    } else {
        let trailing = source[at..].lines().next().unwrap_or_default();
        (at + trailing.len(), format!("{nl}{nl}{config}"))
    };
    Some((at..at, Some(text)))
}

fn project_header(path: &str, project: &Project, tool: &str) -> Option<Span> {
    if project.tool_config(path, tool).is_some() {
        return None;
    }
    let table = project
        .get(&["project"])
        .or_else(|| project.get(&["dependency-groups"]))?;
    Some(Span::new(path, project.doc.raw(), table.span()?))
}
