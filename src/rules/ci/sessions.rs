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

use super::{Analysis, Check, Finding, Fix, Rule, Span, Workflow, location, yaml_range};
use anyhow::Result;
use regex::Regex;
use std::{collections::BTreeSet, ops::Range, sync::LazyLock};

pub const FORMAT: Rule = Rule {
    code: "CI104",
    name: "invalid-nox-session-list",
    explanation: include_str!("../../../docs/rules/CI104.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Workflow {
        configs: &[],
        run: |wf, path, inputs, skipped| check(wf, path, inputs, skipped, &FORMAT),
    },
};

pub const MISSING: Rule = Rule {
    code: "CI105",
    name: "missing-test-session",
    explanation: include_str!("../../../docs/rules/CI105.md"),
    default: false,
    fix: Fix::None,
    check: Check::Workflow {
        configs: &["noxfile.py"],
        run: |wf, path, inputs, skipped| check(wf, path, inputs, skipped, &MISSING),
    },
};

fn session_list(value: &str) -> Option<Vec<String>> {
    let names = serde_json::from_str::<Vec<String>>(value).ok()?;
    (!names.is_empty()
        && names
            .iter()
            .all(|s| !s.trim().is_empty() && !s.starts_with('-') && !s.contains('\0')))
    .then_some(names)
}

fn single_name(value: &str) -> bool {
    value.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        && !matches!(value, "null" | "true" | "false")
}

/// Enumerate literal choices only when the whole matrix axis is known.
fn choices<'a>(job: &'a super::Job, input: &'a str) -> Option<Vec<&'a str>> {
    if !input.contains("${{") {
        return Some(vec![input]);
    }
    let expr = input
        .trim()
        .strip_prefix("${{")?
        .strip_suffix("}}")?
        .trim()
        .strip_prefix("matrix.")?;
    let matrix = job.strategy.as_ref()?.get("matrix")?.as_object()?;
    static BRANCH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^([a-zA-Z_][\w-]*)\s*==\s*'([^']+)'\s*&&\s*'([^']+)'\s*\|\|\s*'([^']+)'$")
            .unwrap()
    });
    let branch = BRANCH.captures(expr).map(|c| c.extract::<4>().1);
    let key = branch.map_or(expr, |[key, ..]| key);
    let mut values = if matrix.len() == 1 && matrix.contains_key("include") {
        matrix["include"]
            .as_array()?
            .iter()
            .map(|row| row.get(key)?.as_str())
            .collect::<Option<Vec<_>>>()?
    } else if matrix.contains_key("include") || matrix.contains_key("exclude") {
        return None;
    } else {
        matrix
            .get(key)?
            .as_array()?
            .iter()
            .map(|v| v.as_str())
            .collect::<Option<Vec<_>>>()?
    };
    if values.is_empty() || values.iter().any(|s| s.contains("${{")) {
        return None;
    }
    if let Some([_, target, yes, no]) = branch {
        for value in &mut values {
            *value = if value.eq_ignore_ascii_case(target) {
                yes
            } else {
                no
            };
        }
    }
    Some(values)
}

fn wrap(source: &str, range: Range<usize>, value: &str) -> Option<String> {
    if !single_name(value) || !source[..range.start].trim_end().ends_with("sessions:") {
        return None;
    }
    // Never edit a shared anchor, alias, expression or folded block.
    let raw = &source[range];
    (raw == value || raw == format!("'{value}'") || raw == format!("\"{value}\""))
        .then(|| format!("'[\"{value}\"]'"))
}

fn check(
    workflow: &Workflow,
    path: &str,
    inputs: &Analysis,
    skipped: &mut Vec<String>,
    rule: &Rule,
) -> Result<Vec<Finding>> {
    let source = &inputs.files[path];
    let mut findings = Vec::new();
    for (job, call) in &workflow.jobs {
        let Some(uses) = call.calls("reusable-python-tests.yml@") else {
            continue;
        };
        for (field, input, default) in [
            ("sessions", &call.with.sessions, r#"["minimums","tests"]"#),
            (
                "draft-sessions",
                &call.with.draft_sessions,
                r#"["tests-3.14"]"#,
            ),
        ] {
            let (raw, range) = match input {
                Some(input) => (
                    input.value.as_str().unwrap_or_default(),
                    yaml_range(input, source)?,
                ),
                None if rule.code == FORMAT.code => continue,
                None => (default, location(path, source, uses)?.bytes),
            };
            let Some(values) = choices(call, raw) else {
                skipped.push(format!(
                    "{} dynamic {field} at {path} (job {job})",
                    rule.code
                ));
                continue;
            };
            let mut names = BTreeSet::new();
            for text in values {
                if let Some(list) = session_list(text) {
                    if rule.code == MISSING.code {
                        names.extend(list);
                    }
                } else if rule.code == FORMAT.code {
                    let message = format!(
                        "Job `{job}` needs a JSON array of Nox session names for `{field}`"
                    );
                    findings.push(Finding {
                        code: FORMAT.code,
                        severity: Default::default(),
                        primary: Span::new(path, source, range.clone()),
                        related: None,
                        message,
                        help: r#"Use a nonempty array such as '["tests"]' with no blank names or flags"#.into(),
                        replacement: if workflow.has_anchors { None } else { wrap(source, range.clone(), text) },
                    });
                    break;
                } else if single_name(text) {
                    // Keep the name diagnostic stable across the CI104 migration.
                    names.insert(text.to_string());
                }
            }
            if names.is_empty() {
                continue;
            }
            let nox = inputs.nox()?;
            for name in names {
                match nox.map_or(Some(false), |file| file.has_session(&name)) {
                    Some(true) => continue,
                    None => {
                        skipped.push(format!(
                            "CI105 dynamic Nox registration for `{name}` at {path} (job {job})"
                        ));
                        continue;
                    }
                    Some(false) => (),
                }
                let message = format!(
                    "Job `{job}` requests `{name}` in `{field}` but Nox has no matching session"
                );
                let token = format!("\"{name}\"");
                let bytes = source[range.clone()].find(&token).map_or_else(
                    || range.clone(),
                    |i| range.start + i + 1..range.start + i + token.len() - 1,
                );
                findings.push(Finding {
                    code: MISSING.code,
                    severity: Default::default(),
                    primary: Span::new(path, source, bytes),
                    related: None,
                    message,
                    help: format!(
                        "Register the session in noxfile.py or change `{field}` for this job"
                    ),
                    replacement: None,
                });
            }
        }
    }
    Ok(findings)
}
