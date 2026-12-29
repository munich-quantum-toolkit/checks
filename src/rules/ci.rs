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

pub(super) mod artifacts;
pub(super) mod defaults;
pub(super) mod docs;
pub(super) mod filters;
pub(super) mod gates;
pub(super) mod notes;
pub(super) mod presets;
pub(super) mod sessions;

use super::{Analysis, Check, Fix, Rule, package::PATH, selectors};
use crate::{
    HOOK_CONFIGS,
    diagnostic::{Finding, Span},
};
use anyhow::{Context, Result};
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;
use serde_saphyr::Spanned;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ops::Range,
    rc::Rc,
    sync::LazyLock,
};

pub const TY_HOOK: Rule = rule!(
    "CI101",
    "missing-ty-hook",
    Fix::None,
    Check::Workflow {
        configs: &HOOK_CONFIGS,
        run: check_ty,
    },
);

pub const VERSION: Rule = rule!(
    "CI102",
    "outdated-mqt-workflows",
    Fix::Migration,
    Check::Workflow {
        configs: &[],
        run: check_version,
    },
);

pub const STUBS: Rule = rule!(
    "CI103",
    "missing-stubs-session",
    Fix::None,
    Check::Workflow {
        configs: &["noxfile.py"],
        run: |wf, path, inputs, skipped| check_session(wf, path, inputs, skipped, &STUBS),
    },
);

const WORKFLOWS: &str = "munich-quantum-toolkit/workflows/.github/workflows/";
const LINTER: &str = "reusable-python-linter.yml@";
const ACTIONS: &str = "munich-quantum-toolkit/workflows/.github/actions/";
const MINIMUM: &str = "v3.1.2";
const PIN: &str = "13350d1839a72acdcc87c1b12a9239faf5899b5d";

#[derive(Default, Deserialize)]
pub struct Workflow {
    #[serde(skip)]
    has_anchors: bool,
    #[serde(default)]
    on: Value,
    #[serde(default)]
    jobs: BTreeMap<String, Job>,
    defaults: Option<Value>,
}

#[derive(Deserialize)]
struct Step {
    uses: Option<Spanned<String>>,
    run: Option<Spanned<String>>,
    #[serde(rename = "if")]
    condition: Option<Value>,
    #[serde(rename = "working-directory")]
    working_directory: Option<Value>,
    #[serde(default)]
    with: BTreeMap<String, Spanned<Value>>,
}

impl Step {
    fn input(&self, name: &str) -> Option<&Spanned<Value>> {
        self.with
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    }

    fn uses(&self, action: &str) -> bool {
        self.uses
            .as_ref()
            .is_some_and(|s| s.value.starts_with(action))
    }
}

#[derive(Deserialize)]
struct Job {
    uses: Option<Spanned<String>>,
    strategy: Option<Value>,
    needs: Option<Spanned<Value>>,
    #[serde(default)]
    steps: Vec<Step>,
    defaults: Option<Value>,
    #[serde(rename = "if", default, deserialize_with = "present")]
    condition: Option<Spanned<Value>>,
    #[serde(default)]
    with: BTreeMap<String, Spanned<Value>>,
}

// Keep explicit nulls distinct from omitted keys when applying workflow defaults.
fn present<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<Spanned<Value>>, D::Error> {
    Spanned::deserialize(de).map(Some)
}

impl Job {
    /// Enumerate literal choices only when the whole matrix axis is known.
    fn choices<'a>(&'a self, input: &'a str) -> Option<Vec<&'a str>> {
        if !input.contains("${{") {
            return Some(vec![input]);
        }
        let expr = input
            .trim()
            .strip_prefix("${{")?
            .strip_suffix("}}")?
            .trim()
            .strip_prefix("matrix.")?;
        let matrix = self.strategy.as_ref()?.get("matrix")?.as_object()?;
        static BRANCH: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^([a-zA-Z_][\w-]*)\s*==\s*'([^']+)'\s*&&\s*'([^']+)'\s*\|\|\s*'([^']+)'$")
                .unwrap()
        });
        let branch = BRANCH.captures(expr).map(|c| c.extract::<4>().1);
        let key = branch.map_or(expr, |[key, ..]| key);
        if matrix.contains_key("exclude") {
            return None;
        }
        let mut values = Vec::new();
        if let Some(axis) = matrix.get(key) {
            for value in axis.as_array()? {
                values.push(value.as_str()?);
            }
        } else if matrix.len() != 1 || !matrix.contains_key("include") {
            return None;
        }
        if let Some(rows) = matrix.get("include") {
            for row in rows.as_array()? {
                match row.as_object()?.get(key) {
                    Some(value) => values.push(value.as_str()?),
                    None if matrix.contains_key(key) => (),
                    None => return None,
                }
            }
        }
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
        values.sort_unstable();
        values.dedup();
        Some(values)
    }

    fn cpp_workflow(&self) -> Option<(&str, &Spanned<String>)> {
        let uses = self.uses.as_ref()?;
        let (kind, _) = uses
            .value
            .strip_prefix(WORKFLOWS)?
            .strip_prefix("reusable-cpp-")?
            .split_once(".yml@")?;
        Some((kind, uses))
    }

    fn calls(&self, workflow: &str) -> Option<&Spanned<String>> {
        let uses = self.uses.as_ref()?;
        uses.value
            .strip_prefix(WORKFLOWS)?
            .starts_with(workflow)
            .then_some(uses)
    }
}

pub(super) fn parse_yaml<T: serde::de::DeserializeOwned>(source: &str) -> Result<(T, bool)> {
    // An anchor on a parent mapping can share an otherwise plain scalar.
    let anchors = Rc::new(Cell::new(false));
    let seen = Rc::clone(&anchors);
    let record = move |stats: serde_saphyr::budget::BudgetReport| seen.set(stats.anchors != 0);
    let options = serde_saphyr::options! {
        budget_report_cb: Some(Rc::new(RefCell::new(record))),
    };
    let model = serde_saphyr::from_str_with_options(source, options)?;
    Ok((model, anchors.get()))
}

impl Workflow {
    pub fn parse(source: &str) -> Result<Self> {
        if ![WORKFLOWS, ACTIONS, gates::ACTION, artifacts::ACTION]
            .iter()
            .any(|prefix| source.contains(prefix))
            && !selectors::candidate(source)
        {
            return Ok(Self::default());
        }
        let (mut workflow, anchors) = parse_yaml::<Self>(source)?;
        workflow.has_anchors = anchors;
        Ok(workflow)
    }

    fn lint_jobs<'a>(
        &'a self,
        path: &str,
        rule: &Rule,
        skipped: &mut Vec<String>,
    ) -> Vec<(&'a str, &'a Spanned<String>)> {
        let mut calls = Vec::new();
        for (job, call) in &self.jobs {
            let Some(uses) = call.calls(LINTER) else {
                continue;
            };
            let (field, default) = if rule.code == TY_HOOK.code {
                ("enable-ty", true)
            } else {
                ("check-stubs", false)
            };
            let enabled = call
                .with
                .get(field)
                .map_or(Some(default), |v| match &v.value {
                    Value::String(s) => s.parse().ok(),
                    Value::Null => Some(default),
                    value => value.as_bool(),
                });
            match enabled {
                Some(false) => (),
                Some(true) => calls.push((job.as_str(), uses)),
                _ => skipped.push(format!(
                    "{} dynamic {field} at {path} (job {job})",
                    rule.code
                )),
            }
        }
        calls
    }
}

pub const SELECTOR: Rule = rule!(
    "CI116",
    "workflow-dependency-selector",
    Fix::Migration,
    Check::Workflow {
        configs: &[PATH],
        run: |wf, path, inputs, _| shell(wf, path, inputs),
    },
);

fn shell(workflow: &Workflow, path: &str, inputs: &Analysis) -> Result<Vec<Finding>> {
    let source = &inputs.files[path];
    let redirected = |defaults: &Option<Value>| {
        defaults
            .as_ref()
            .and_then(|d| d.get("run")?.get("working-directory"))
            .is_some()
    };
    if !inputs.files.contains_key(PATH)
        || !selectors::candidate(source)
        || redirected(&workflow.defaults)
    {
        return Ok(vec![]);
    }
    let project = inputs.project()?;
    let mut findings = Vec::new();
    for job in workflow.jobs.values().filter(|j| !redirected(&j.defaults)) {
        for step in &job.steps {
            let Some(run) = &step.run else { continue };
            if step.working_directory.is_some() || !selectors::candidate(&run.value) {
                continue;
            }
            let raw = source[yaml_range(run, source)?].trim();
            let Some(script) = super::unquote(raw) else {
                continue;
            };
            let decoded = run.value.trim();
            let mut visit =
                |line| findings.extend(selectors::shell(&SELECTOR, path, source, line, project));
            // YAML folds some newlines into spaces. Keep byte positions in the original scalar.
            if !decoded.contains('\n')
                && script
                    .split_ascii_whitespace()
                    .eq(decoded.split_ascii_whitespace())
            {
                visit(script);
            } else if script
                .lines()
                .map(str::trim)
                .eq(decoded.lines().map(str::trim))
            {
                for line in script.lines() {
                    let line = line.trim();
                    if matches!(
                        line.split_whitespace().next(),
                        Some("cd" | "pushd" | "popd")
                    ) || line.contains("<<")
                        || line.ends_with('\\')
                    {
                        break;
                    }
                    visit(line);
                }
            }
        }
    }
    if workflow.has_anchors {
        for finding in &mut findings {
            finding.replacement = None;
        }
    }
    Ok(findings)
}

fn check_ty(
    workflow: &Workflow,
    path: &str,
    inputs: &Analysis,
    skipped: &mut Vec<String>,
) -> Result<Vec<Finding>> {
    let files = inputs.files;
    let source = &files[path];
    let calls = workflow.lint_jobs(path, &TY_HOOK, skipped);
    if calls.is_empty() {
        return Ok(vec![]);
    }
    let selection = inputs.select_hook("ty", None)?;
    if selection.runnable {
        return Ok(vec![]);
    }
    let name = inputs.hook_config().unwrap_or(".pre-commit-config.yaml");
    let (reason, action) = if selection.first.is_some() {
        (
            "no matching hook runs at the pre-commit or manual stage",
            "Enable the pre-commit or manual stage",
        )
    } else {
        (
            "no root hook has that ID or alias",
            "Configure the `ty` hook",
        )
    };
    let mut findings = Vec::new();
    for (job, uses) in calls {
        findings.push(Finding {
            code: TY_HOOK.code,
            severity: Default::default(),
            primary: location(path, source, uses)?,
            related: selection
                .first
                .and_then(|id| location(name, &files[name], id).ok()),
            message: format!("Job `{job}` requests `ty` but {reason}"),
            help: format!("{action} in {name} or set `enable-ty: false` for this job"),
            replacement: None,
        });
    }
    Ok(findings)
}

pub(super) fn yaml_range<T>(value: &Spanned<T>, source: &str) -> Result<Range<usize>> {
    yaml_bytes(&value.referenced, source)
}

fn yaml_bytes(location: &serde_saphyr::Location, source: &str) -> Result<Range<usize>> {
    let span = location.span();
    let start = span.byte_offset().context("missing YAML byte offset")? as usize;
    let end = start + span.byte_len().context("missing YAML byte length")? as usize;
    source.get(start..end).context("invalid YAML span")?;
    Ok(start..end)
}

fn insert_before(
    source: &str,
    value: Range<usize>,
    key: &str,
    input: &str,
    shared: bool,
) -> (Range<usize>, Option<String>) {
    let Some(prefix) = source[..value.start]
        .trim_end()
        // Block scalar spans start after the header.
        .rsplit_once(':')
        .filter(|(_, style)| {
            style.is_empty()
                || (!style.contains('\n') && style.trim_start().starts_with(['|', '>']))
        })
        .and_then(|(name, _)| name.strip_suffix(key))
    else {
        return (value, None);
    };
    let indent = prefix.rsplit('\n').next().unwrap();
    let span = prefix.len()..prefix.len() + key.len();
    let fix = (!shared && indent.trim().is_empty()).then(|| {
        let newline = if source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        format!("{input}{newline}{indent}{key}")
    });
    (span, fix)
}

fn quoted_range(source: &str, range: &Range<usize>, value: &str) -> Option<Range<usize>> {
    let text = format!("\"{value}\"");
    let mut matches = source[range.clone()].match_indices(&text);
    let start = range.start + matches.next()?.0;
    matches
        .next()
        .is_none()
        .then_some(start + 1..start + text.len() - 1)
}

fn literal(raw: &str, value: &str) -> bool {
    raw == value || raw == format!("'{value}'") || raw == format!("\"{value}\"")
}

pub(super) fn location(path: &str, source: &str, uses: &Spanned<String>) -> Result<Span> {
    Ok(string_span(
        path,
        source,
        yaml_range(uses, source)?,
        &uses.value,
    ))
}

fn string_span(path: &str, source: &str, range: Range<usize>, text: &str) -> Span {
    let start = range.start;
    let range = source[range.clone()]
        .find(text)
        .map_or(range, |i| start + i..start + i + text.len());
    Span::new(path, source, range)
}

fn check_version(
    workflow: &Workflow,
    path: &str,
    inputs: &Analysis,
    _: &mut Vec<String>,
) -> Result<Vec<Finding>> {
    let source = &inputs.files[path];
    let minimum = super::version_triplet(&MINIMUM[1..]).unwrap();
    let mut findings = Vec::new();
    for uses in workflow.jobs.values().flat_map(|job| {
        job.uses
            .iter()
            .chain(job.steps.iter().filter_map(|step| step.uses.as_ref()))
    }) {
        let value = &uses.value;
        if !value.starts_with(WORKFLOWS) && !value.starts_with(ACTIONS) {
            continue;
        }
        let revision = value.split_once('@').map_or("", |(_, rev)| rev);
        let pinned = revision.len() == 40 && revision.bytes().all(|b| b.is_ascii_hexdigit());
        // A shared scalar's release comment lives at the definition.
        let end = yaml_bytes(&uses.defined, source)?.end;
        let tail = source[end..].lines().next().unwrap_or_default().trim_end();
        let tag = if pinned {
            tail.trim_start()
                .strip_prefix('#')
                .unwrap_or_default()
                .trim_start()
        } else {
            revision
        };
        let version = tag.strip_prefix('v').and_then(super::version_triplet);
        let known_pin = revision.eq_ignore_ascii_case(PIN);
        let matches_pin = !pinned || (version == Some(minimum)) == known_pin;
        if matches_pin && version.is_some_and(|v| v >= minimum) {
            continue;
        }

        let mut range = yaml_range(uses, source)?;
        let raw = &source[range.clone()];
        let replacement = (!workflow.has_anchors
            && literal(raw, value)
            && (version.is_some_and(|v| v < minimum) || known_pin)
            && (tail.is_empty() || (pinned && version.is_some())))
        .then(|| {
            range.end += tail.len();
            let updated = raw.replace(&format!("@{revision}"), &format!("@{PIN}"));
            format!("{updated} # {MINIMUM}")
        });
        findings.push(Finding {
            code: VERSION.code,
            severity: Default::default(),
            primary: Span::new(path, source, range),
            related: None,
            message: format!(
                "Expected MQT Workflows {MINIMUM} or newer with a matching release tag"
            ),
            help: format!(
                "Use {PIN} # {MINIMUM} or a newer release and review changed inputs and defaults"
            ),
            replacement,
        });
    }
    Ok(findings)
}

fn check_session(
    workflow: &Workflow,
    path: &str,
    inputs: &Analysis,
    skipped: &mut Vec<String>,
    rule: &Rule,
) -> Result<Vec<Finding>> {
    let (name, helper, calls) = if rule.code == STUBS.code {
        (
            "stubs",
            super::bind::STUBS,
            workflow.lint_jobs(path, rule, skipped),
        )
    } else {
        ("docs", "mqt.nox.docs", docs::builders(workflow))
    };
    if calls.is_empty() {
        return Ok(vec![]);
    }
    let mut related = None;
    if let Some(nox) = inputs.nox()? {
        match nox.has_session(name) {
            Some(true) => return Ok(vec![]),
            None => {
                skipped.push(format!(
                    "{} dynamic Nox session registration for {path}",
                    rule.code
                ));
                return Ok(vec![]);
            }
            Some(false) => {
                related = nox.calls(helper).find_map(|call| {
                    let function = call.child_by_field_name("function")?;
                    Some((nox.source, function))
                });
            }
        }
    }
    let mut findings = Vec::new();
    for (job, uses) in calls {
        findings.push(Finding {
            code: rule.code,
            severity: Default::default(),
            primary: location(path, &inputs.files[path], uses)?,
            related: related
                .map(|(source, function)| Span::new("noxfile.py", source, function.byte_range())),
            message: format!("Job `{job}` requires a Nox `{name}` session"),
            help: if name == "stubs" {
                "Register a `stubs` session in noxfile.py or disable `check-stubs` for this job"
                    .into()
            } else {
                "Register a `docs` session in noxfile.py for the documentation build".into()
            },
            replacement: None,
        });
    }
    Ok(findings)
}
