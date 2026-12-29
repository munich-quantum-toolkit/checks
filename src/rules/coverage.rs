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
use crate::diagnostic::{Finding, Span};
use std::ops::Range;
use toml_edit::{Item, TableLike};

pub const OPTIONS: Rule = rule!(
    "PKG109",
    "misplaced-coverage-options",
    Fix::Migration,
    Check::Project(misplaced),
);

pub const EXCLUSIONS: Rule = rule!(
    "PKG113",
    "broad-coverage-exclusion",
    Fix::Migration,
    Check::Project(exclusions),
);

fn exclusions(project: &Project) -> Vec<Finding> {
    let Some(report) = project.get(&["tool", "coverage", "report"]) else {
        return vec![];
    };
    let defaults = report.get("exclude_lines").is_none();
    ["exclude_also", "exclude_lines"]
        .into_iter()
        .filter_map(|key| report.get(key)?.as_array())
        .flatten()
        .filter_map(|item| {
            let pattern = item.as_str()?;
            let risk = match pattern {
                r"\.\.\." => "also matches annotations such as `tuple[int, ...]`",
                "..." => "matches any three characters",
                "if TYPE_CHECKING:" => "also matches text outside a type-checking guard",
                _ => return None,
            };
            let (primary, replacement) = project.array_line_edit(item, defaults);
            Some(Finding {
                code: EXCLUSIONS.code,
                severity: Default::default(),
                primary,
                related: None,
                message: format!("Coverage exclusion `{pattern}` {risk}"),
                help: "Use Coverage.py's default exclusions for ellipses and type-checking guards"
                    .into(),
                replacement,
            })
        })
        .collect()
}

fn misplaced(project: &Project) -> Vec<Finding> {
    let source = project.doc.raw();
    let Some(coverage) = project.get(&["tool", "coverage"]) else {
        return vec![];
    };
    let Some(table) = coverage.as_table_like() else {
        return vec![];
    };
    let finding = |names: &str, range, replacement| Finding {
        code: OPTIONS.code,
        severity: Default::default(),
        primary: Span::new(PATH, source, range),
        related: None,
        message: format!("Coverage.py ignores {names} under [tool.coverage]"),
        help: "Put each option in a section such as [tool.coverage.run] or [tool.coverage.report]"
            .into(),
        replacement,
    };
    let options: Vec<_> = table.iter().filter(|(_, v)| !v.is_table_like()).collect();
    if let Some((range, text)) = merge_block(source, coverage, &options) {
        let names = options
            .iter()
            .map(|(key, _)| *key)
            .collect::<Vec<_>>()
            .join(", ");
        return vec![finding(&names, range, Some(text))];
    }
    options
        .into_iter()
        .filter_map(|(key, v)| {
            let span = table.key(key)?.span()?;
            let edit =
                prefix(table, key, v).map(|name| format!("{name}.{}", &source[span.clone()]));
            Some(finding(key, span, edit))
        })
        .collect()
}

fn prefix(table: &dyn TableLike, key: &str, value: &Item) -> Option<&'static str> {
    let name = section(key, value)?;
    if let Some(target) = table.get(name) {
        let target = target.as_table_like()?;
        if !target.is_dotted() || target.contains_key(key) {
            return None;
        }
    }
    Some(name)
}

fn section(key: &str, value: &Item) -> Option<&'static str> {
    match key {
        "branch" | "parallel" | "relative_files" | "cover_pylib" | "sigterm" | "timid" => {
            value.is_bool().then_some("run")
        }
        "source" | "source_dirs" | "source_pkgs" => value
            .as_array()?
            .iter()
            .all(|v| v.is_str())
            .then_some("run"),
        "show_missing"
        | "skip_empty"
        | "skip_covered"
        | "ignore_errors"
        | "include_namespace_packages" => value.is_bool().then_some("report"),
        "precision" => (0..=9).contains(&value.as_integer()?).then_some("report"),
        "fail_under" => match value.as_integer() {
            Some(n) => (0..=100).contains(&n),
            None => (0.0..=100.0).contains(&value.as_float()?),
        }
        .then_some("report"),
        _ => None,
    }
}

// A dotted key cannot extend a table with an explicit header.
fn merge_block(
    source: &str,
    table: &Item,
    options: &[(&str, &Item)],
) -> Option<(Range<usize>, String)> {
    let &(first, value) = options.first()?;
    let name = section(first, value)?;
    let target = table.get(name)?.as_table()?;
    let header = table.span()?;
    let end = options.last()?.1.span()?.end;
    let dest = target.span()?;
    let body = source.get(header.end..end)?;
    let between = source
        .get(end..dest.start)?
        .trim_start_matches(['\r', '\n']);
    let mut lines = between.lines();
    if let Some(first) = lines.next()
        && (!first.starts_with("[tool.coverage.") || lines.any(|l| l.trim_start().starts_with('[')))
    {
        return None;
    }
    if &source[header.clone()] != "[tool.coverage]"
        || source[dest.clone()] != format!("[tool.coverage.{name}]")
        || body.contains('#')
        || body.lines().count() != options.len() + 1
        || !matches!(source[dest.end..].lines().next(), None | Some(""))
        || options.iter().any(|&(k, v)| section(k, v) != Some(name))
    {
        return None;
    }
    if options.iter().all(|&(key, _)| !target.contains_key(key)) {
        return Some((
            header.start..dest.end,
            format!("{between}[tool.coverage.{name}]{body}"),
        ));
    }
    for &(key, value) in options {
        if source[value.span()?] != source[target.get(key)?.span()?] {
            return None;
        }
    }
    Some((header.start..dest.start - between.len(), String::new()))
}
