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
use serde::de::{Deserializer, Error, MapAccess, Visitor};
use std::{collections::BTreeSet, fmt, ops::Range, sync::LazyLock};

pub const FORMAT: Rule = Rule {
    code: "CI106",
    name: "invalid-change-filters",
    explanation: include_str!("../../../docs/rules/CI106.md"),
    default: false,
    fix: Fix::Safe,
    check: Check::Workflow {
        configs: &[],
        run: check_maps,
    },
};

pub const MISSING: Rule = Rule {
    code: "CI107",
    name: "unknown-change-filter",
    explanation: include_str!("../../../docs/rules/CI107.md"),
    default: false,
    fix: Fix::None,
    check: Check::Workflow {
        configs: &[],
        run: check_conditions,
    },
};

const DETECTOR: &str = "reusable-change-detection.yml@";
const BUILTINS: [&str; 6] = [
    "docs",
    "cpp-tests",
    "cpp-linter",
    "python-tests",
    "python-linter",
    "cd",
];

// A JSON object decoded into a map would silently discard duplicate keys.
struct Filters {
    additional: bool,
}

impl<'de> Visitor<'de> for Filters {
    type Value = BTreeSet<String>;

    fn expecting(&self, out: &mut fmt::Formatter) -> fmt::Result {
        out.write_str("a JSON object mapping filter names to arrays of path globs")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
        let mut names = BTreeSet::new();
        let mut outputs = BTreeSet::new();
        if self.additional {
            outputs.extend(["changes".to_owned(), "__proto__".to_owned()]);
            for name in BUILTINS {
                outputs.extend([name.to_owned(), format!("{name}_count")]);
            }
        }
        while let Some((name, globs)) = map.next_entry::<String, Vec<String>>()? {
            if globs.iter().any(|g| g.trim().is_empty()) {
                return Err(M::Error::custom(format!("blank path glob for `{name}`")));
            }
            let key = name.to_ascii_lowercase();
            if self.additional {
                if key.is_empty()
                    || !key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                {
                    return Err(M::Error::custom(format!("invalid filter name `{name}`")));
                }
                if !outputs.insert(format!("{key}_count")) {
                    return Err(M::Error::custom(format!(
                        "conflicting count output for `{name}`"
                    )));
                }
            } else if !BUILTINS.contains(&key.as_str()) {
                return Err(M::Error::custom(format!(
                    "unknown built-in filter `{name}`"
                )));
            }
            if !outputs.insert(key) {
                return Err(M::Error::custom(format!(
                    "conflicting filter name `{name}`"
                )));
            }
            names.insert(name);
        }
        Ok(names)
    }
}

fn names(raw: &str, additional: bool) -> serde_json::Result<BTreeSet<String>> {
    let mut de = serde_json::Deserializer::from_str(raw);
    let result = (&mut de).deserialize_map(Filters { additional })?;
    de.end()?;
    Ok(result)
}

fn key_range(source: &str, range: &Range<usize>, text: &str) -> Option<Range<usize>> {
    let mut matches = source[range.clone()].match_indices(text);
    let start = range.start + matches.next()?.0;
    matches
        .next()
        .is_none()
        .then_some(start + 1..start + text.len() - 1)
}

fn check_maps(
    wf: &Workflow,
    path: &str,
    inputs: &Analysis,
    skipped: &mut Vec<String>,
) -> Result<Vec<Finding>> {
    let source = &inputs.files[path];
    let mut findings = Vec::new();
    for (job, call) in &wf.jobs {
        if call.calls(DETECTOR).is_none() {
            continue;
        }
        for (field, input) in [
            ("extend-default-filters", &call.with.extend_default_filters),
            ("additional-filters", &call.with.additional_filters),
        ] {
            let Some(input) = input else { continue };
            let raw = input.value.as_str().unwrap_or_default();
            if raw.contains("${{") {
                skipped.push(format!("CI106 dynamic `{field}` at {path} (job {job})"));
                continue;
            }
            let range = yaml_range(input, source)?;
            let additional = field == "additional-filters";
            let declared = match names(raw, additional) {
                Ok(names) => names,
                Err(err) => {
                    findings.push(Finding {
                        code: FORMAT.code,
                        severity: Default::default(),
                        primary: Span::new(path, source, range),
                        related: None,
                        message: format!("Job `{job}` has invalid `{field}`: {err}"),
                        help: "Map unique filter names to JSON arrays of nonempty globs".into(),
                        replacement: None,
                    });
                    continue;
                }
            };
            if additional {
                continue;
            }
            for name in declared {
                let key = name.to_ascii_lowercase();
                if key == name {
                    continue;
                }
                let span = key_range(source, &range, &format!("\"{name}\""));
                let replacement = span
                    .as_ref()
                    .filter(|s| {
                        !wf.has_anchors && source[s.end + 1..].trim_start().starts_with(':')
                    })
                    .map(|_| key.clone());
                findings.push(Finding {
                    code: FORMAT.code,
                    severity: Default::default(),
                    primary: Span::new(path, source, span.unwrap_or_else(|| range.clone())),
                    related: None,
                    message: format!("Job `{job}` extends `{name}` with the wrong capitalization"),
                    help: format!("Use the built-in name `{key}`"),
                    replacement,
                });
            }
        }
    }
    Ok(findings)
}

fn check_conditions(
    wf: &Workflow,
    path: &str,
    inputs: &Analysis,
    skipped: &mut Vec<String>,
) -> Result<Vec<Finding>> {
    static CONTAINS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)\bcontains\s*\(\s*fromjson\s*\(\s*needs\.([a-z_][a-z0-9_-]*)",
            r"\.outputs\.matched-additional-filters\s*\)\s*,\s*'([^']*)'\s*\)"
        ))
        .unwrap()
    });
    let source = &inputs.files[path];
    let mut findings = Vec::new();
    if !wf.jobs.values().any(|j| j.calls(DETECTOR).is_some()) {
        return Ok(findings);
    }
    for (job, caller) in &wf.jobs {
        let Some(condition) = &caller.condition else {
            continue;
        };
        for caps in CONTAINS.captures_iter(condition.value.as_str().unwrap_or_default()) {
            let (expr, [producer, name]) = caps.extract();
            let Some((_, call)) = wf
                .jobs
                .iter()
                .find(|(id, _)| id.eq_ignore_ascii_case(producer))
            else {
                continue;
            };
            let Some(uses) = call.calls(DETECTOR) else {
                continue;
            };
            let raw = call
                .with
                .additional_filters
                .as_ref()
                .map_or("{}", |v| v.value.as_str().unwrap_or_default());
            if raw.contains("${{") {
                skipped.push(format!(
                    "CI107 dynamic filters for `{producer}` at {path} (job {job})"
                ));
                continue;
            }
            let Ok(declared) = names(raw, true) else {
                continue;
            };
            if declared.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                continue;
            }
            let range = yaml_range(condition, source)?;
            let span = source[range.clone()].find(expr).map_or(range.clone(), |i| {
                let start =
                    range.start + i + caps.get(2).unwrap().start() - caps.get(0).unwrap().start();
                start..start + name.len()
            });
            findings.push(Finding {
                code: MISSING.code,
                severity: Default::default(),
                primary: Span::new(path, source, span),
                related: Some(super::location(path, source, uses)?),
                message: format!(
                    "Job `{job}` checks `{name}` but `{producer}` never reports this filter"
                ),
                help: format!("Use a name from `additional-filters` in `{producer}`"),
                replacement: None,
            });
        }
    }
    Ok(findings)
}
