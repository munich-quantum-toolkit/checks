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

use super::{Check, Fix, Project, Rule, newline, package::PATH, setting_line};
use crate::diagnostic::Violation;

pub(super) mod namespace;

pub(super) const RUFF_CONFIGS: &[&str] = &[".ruff.toml", "ruff.toml", PATH];

pub const RUFF: Rule = rule!(
    "LINT101",
    "ruff-select-all",
    Fix::Migration,
    Check::Tool {
        configs: RUFF_CONFIGS,
        run: |project| ruff(project).into_iter().collect(),
    },
);

pub const TY: Rule = rule!(
    "LINT102",
    "ty-all-errors",
    Fix::Migration,
    Check::Tool {
        configs: &["ty.toml", PATH],
        run: |project| ty(project).into_iter().collect(),
    },
);

pub const DOCSTRINGS: Rule = rule!(
    "LINT103",
    "ruff-docstring-code-format",
    Fix::Migration,
    Check::Tool {
        configs: RUFF_CONFIGS,
        run: |project| docstrings(project).into_iter().collect(),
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

fn preview(project: &Project) -> Vec<Violation> {
    let Some(root) = project.tool_config("ruff") else {
        return vec![];
    };
    // A parent can set an independent formatter or linter mode.
    if root.get("extend").is_some() {
        return vec![];
    }
    let Some(global) = root.get("preview").filter(|item| item.is_bool()) else {
        return vec![];
    };
    let source = project.source.text;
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
            Some(Violation {
                message: format!("`{section}.preview` repeats the global Ruff preview setting"),
                help: "Inherit `preview` so a global override affects both tools".into(),
                related: Some(project.source.span(global.span()?)),
                replacement: line.as_ref().map(|_| String::new()),
                primary: project.source.span(line.unwrap_or(span)),
            })
        })
        .collect()
}

fn docstrings(project: &Project) -> Option<Violation> {
    let value = project
        .tool_config("ruff")
        .and_then(|root| root.get("format")?.get("docstring-code-format"));
    let (range, replacement) = if let Some(value) = value {
        if value.as_bool() == Some(true) {
            return None;
        }
        (value.span()?, value.is_bool().then(|| "true".into()))
    } else {
        project.missing_setting("ruff", Some("format"), "docstring-code-format = true")?
    };
    Some(Violation {
        message: "Ruff does not explicitly format docstring examples".into(),
        primary: project.source.span(range),
        related: project.project_header("ruff"),
        help: "Enable `format.docstring-code-format` and review `ruff format --diff`".into(),
        replacement,
    })
}

fn ruff(project: &Project) -> Option<Violation> {
    let root = project.tool_config("ruff");
    let lint = root.and_then(|r| r.get("lint"));
    let value = |name| {
        lint.and_then(|table| table.get(name))
            .or_else(|| root?.get(name))
    };
    let selectors = |name| value(name)?.as_array();
    let source = project.source.text;
    let ignores = || {
        ["ignore", "extend-ignore"]
            .into_iter()
            .filter_map(selectors)
            .flat_map(|list| list.iter())
    };
    if let Some(ignore) = ignores().find(|s| s.as_str() == Some("ALL")) {
        return Some(Violation {
            message: "Ruff ignores `ALL`, so only more specific selectors take effect".into(),
            primary: project.source.span(ignore.span()?),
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
        project.missing_setting("ruff", Some("lint"), setting)?
    };
    Some(Violation {
        message: "Ruff does not explicitly select `ALL`".into(),
        primary: project.source.span(range),
        related: project.project_header("ruff"),
        help: "Include `ALL` and ignore individual rules or files as needed".into(),
        replacement,
    })
}

fn ty(project: &Project) -> Option<Violation> {
    let rules = project.tool_config("ty").and_then(|r| r.get("rules"));
    let (range, replacement) = if let Some(all) = rules.and_then(|r| r.get("all")) {
        if all.as_str() == Some("error") {
            return None;
        }
        (all.span()?, all.as_str().map(|_| "\"error\"".into()))
    } else {
        project.missing_setting("ty", Some("rules"), "all = \"error\"")?
    };
    Some(Violation {
        message: "ty does not enable all rules as errors".into(),
        primary: project.source.span(range),
        related: project.project_header("ty"),
        help: "Set `rules.all` to `\"error\"` and configure specific exceptions separately".into(),
        replacement,
    })
}
