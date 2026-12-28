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

use super::{Analysis, Check, Finding, Fix, Rule, Span, Workflow, yaml_range};
use anyhow::Result;
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;
use serde_saphyr::Spanned;
use std::{collections::BTreeSet, ops::Range, sync::LazyLock};

pub const CONDITION: Rule = Rule {
    code: "CI108",
    name: "implicit-success-gate",
    explanation: include_str!("../../../docs/rules/CI108.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Workflow {
        configs: &[],
        run: |wf, path, inputs, _| check(wf, path, inputs, &CONDITION),
    },
};

pub const EXCEPTIONS: Rule = Rule {
    code: "CI109",
    name: "unknown-gate-job",
    explanation: include_str!("../../../docs/rules/CI109.md"),
    default: false,
    fix: Fix::None,
    check: Check::Workflow {
        configs: &[],
        run: |wf, path, inputs, _| check(wf, path, inputs, &EXCEPTIONS),
    },
};

pub(super) const ACTION: &str = "re-actors/alls-green@";

#[derive(Deserialize)]
pub(super) struct Step {
    uses: Option<String>,
    #[serde(default)]
    with: Options,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Options {
    jobs: Option<Value>,
    allowed_skips: Option<Spanned<Value>>,
    allowed_failures: Option<Spanned<Value>>,
}

impl Step {
    fn gate(&self) -> bool {
        self.uses.as_deref().is_some_and(|s| s.starts_with(ACTION))
            && self
                .with
                .jobs
                .as_ref()
                .and_then(Value::as_str)
                .is_some_and(|s| {
                    s.split_ascii_whitespace()
                        .collect::<String>()
                        .eq_ignore_ascii_case("${{toJSON(needs)}}")
                })
    }
}

fn names(input: &str) -> BTreeSet<String> {
    if !input.contains("${{") {
        return serde_json::from_str(input).unwrap_or_else(|_| csv(input).collect());
    }
    // Accept the literal results in MQT's "condition && 'jobs,' || ''" expressions.
    static RESULT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"&&\s*'([a-zA-Z0-9_,\s-]+)'\s*\)?\s*\|\|\s*(?:''\s*$|\()").unwrap()
    });
    // A single optional CSV fragment can also be interpolated into a list.
    static FORMAT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)&&\s*format\(\s*'([a-z0-9_,\s-]*\{0\}[a-z0-9_,\s-]*)'\s*,",
            r"[^']*&&\s*'([a-z0-9_,\s-]+)'\s*\|\|\s*''\s*\)\s*\|\|\s*''\s*$"
        ))
        .unwrap()
    });
    let mut names = BTreeSet::new();
    let mut rest = input.trim();
    while !rest.is_empty() {
        let Some((expr, tail)) = rest.strip_prefix("${{").and_then(|s| s.split_once("}}")) else {
            return BTreeSet::new();
        };
        for result in RESULT.captures_iter(expr) {
            names.extend(csv(&result[1]));
        }
        if expr.contains("{0}")
            && let Some(result) = FORMAT.captures(expr)
        {
            for fragment in ["", &result[2]] {
                names.extend(csv(&result[1].replace("{0}", fragment)));
            }
        }
        rest = tail.trim_start();
    }
    names
}

fn csv(input: &str) -> impl Iterator<Item = String> + '_ {
    input
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn exception_span(source: &str, bytes: Range<usize>, name: &str) -> Range<usize> {
    let raw = &source[bytes.clone()];
    let boundary = |c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-');
    let mut tokens = raw.match_indices(name).filter(|(i, _)| {
        raw[..*i].chars().next_back().is_none_or(boundary)
            && raw[i + name.len()..].chars().next().is_none_or(boundary)
    });
    match (tokens.next(), tokens.next()) {
        (Some((i, _)), None) => bytes.start + i..bytes.start + i + name.len(),
        _ => bytes,
    }
}

fn insert_condition(
    source: &str,
    needs: Range<usize>,
    shared: bool,
) -> (Range<usize>, Option<String>) {
    let Some(prefix) = source[..needs.start].trim_end().strip_suffix("needs:") else {
        return (needs, None);
    };
    let indent = prefix.rsplit('\n').next().unwrap();
    let span = prefix.len()..prefix.len() + "needs".len();
    let fix = (!shared && indent.trim().is_empty()).then(|| {
        let newline = if source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        format!("if: always(){newline}{indent}needs")
    });
    (span, fix)
}

fn check(wf: &Workflow, path: &str, inputs: &Analysis, rule: &Rule) -> Result<Vec<Finding>> {
    let source = &inputs.files[path];
    let mut findings = Vec::new();
    for (job, call) in &wf.jobs {
        let Some(needs) = &call.needs else { continue };
        for step in call.steps.iter().filter(|s| s.gate()) {
            let range = yaml_range(needs, source)?;
            if rule.code == CONDITION.code {
                if call.steps.len() == 1 && call.condition.is_none() {
                    let (span, replacement) = insert_condition(source, range, wf.has_anchors);
                    findings.push(Finding {
                        code: rule.code,
                        severity: Default::default(),
                        primary: Span::new(path, source, span),
                        related: None,
                        message: format!(
                            "Gate `{job}` skips evaluation when a dependency fails or is skipped"
                        ),
                        help: "Run the aggregate check with an explicit status condition".into(),
                        replacement,
                    });
                }
                continue;
            }
            let dependencies = &needs.value;
            for (field, input) in [
                ("allowed-skips", &step.with.allowed_skips),
                ("allowed-failures", &step.with.allowed_failures),
            ] {
                let Some(input) = input else { continue };
                let Some(raw) = input.value.as_str() else {
                    continue;
                };
                for name in names(raw).into_iter().filter(|s| !s.is_empty()) {
                    if dependencies == &name
                        || dependencies
                            .as_array()
                            .is_some_and(|items| items.iter().any(|id| id == &name))
                    {
                        continue;
                    }
                    let bytes = yaml_range(input, source)?;
                    let span = exception_span(source, bytes, &name);
                    findings.push(Finding {
                        code: rule.code,
                        severity: Default::default(),
                        primary: Span::new(path, source, span),
                        related: Some(Span::new(path, source, range.clone())),
                        message: format!(
                            "Gate `{job}` lists `{name}` in `{field}` outside its `needs` list"
                        ),
                        help: "Match a direct job ID in `needs` or remove the stale exception"
                            .into(),
                        replacement: None,
                    });
                }
            }
        }
    }
    Ok(findings)
}
