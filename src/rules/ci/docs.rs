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

use super::{Analysis, Check, Finding, Fix, Rule, Span, Spanned, Workflow, location, yaml_range};
use anyhow::Result;
use serde_json::Value;

pub const PUBLISH: Rule = Rule {
    code: "CI113",
    name: "invalid-docs-workflows",
    explanation: include_str!("../../../docs/rules/CI113.md"),
    default: false,
    fix: Fix::None,
    check: Check::Workflow {
        configs: &[crate::WORKFLOWS],
        run: publish,
    },
};

pub const BUILD: Rule = Rule {
    code: "CI114",
    name: "missing-docs-session",
    explanation: include_str!("../../../docs/rules/CI114.md"),
    default: false,
    fix: Fix::None,
    check: Check::Workflow {
        configs: &["noxfile.py"],
        run: |wf, path, inputs, skipped| super::check_session(wf, path, inputs, skipped, &BUILD),
    },
};

const DOCS: &str = "reusable-docs.yml@";

fn triggered(on: &Value, event: &str) -> bool {
    match on {
        Value::Array(events) => events.iter().any(|e| e == event),
        Value::Object(events) => events.contains_key(event),
        _ => on == event,
    }
}

pub(super) fn builders(wf: &Workflow) -> Vec<(&str, &Spanned<String>)> {
    if !["push", "pull_request", "merge_group", "workflow_dispatch"]
        .iter()
        .any(|event| triggered(&wf.on, event))
    {
        return vec![];
    }
    wf.jobs
        .iter()
        .filter_map(|(id, job)| Some((id.as_str(), job.calls(DOCS)?)))
        .collect()
}

fn publish(
    wf: &Workflow,
    path: &str,
    inputs: &Analysis,
    skipped: &mut Vec<String>,
) -> Result<Vec<Finding>> {
    let mut findings = Vec::new();
    if !triggered(&wf.on, "workflow_run") {
        return Ok(findings);
    }
    let source = &inputs.files[path];
    for (job, call) in &wf.jobs {
        let Some(uses) = call.calls(DOCS) else {
            continue;
        };
        let (raw, bytes) = match &call.with.build_workflows {
            Some(input) => (
                input.value.as_str().unwrap_or_default(),
                yaml_range(input, source)?,
            ),
            None => (
                r#"[".github/workflows/ci.yml"]"#,
                location(path, source, uses)?.bytes,
            ),
        };
        let Some(values) = call.choices(raw) else {
            skipped.push(format!(
                "CI113 dynamic build-workflows at {path} (job {job})"
            ));
            continue;
        };
        for text in values {
            let mut issue = |message, range| {
                findings.push(Finding {
                    code: PUBLISH.code,
                    severity: Default::default(),
                    primary: Span::new(path, source, range),
                    related: None,
                    message,
                    help: "List only trusted builder paths as a JSON array in `build-workflows`"
                        .into(),
                    replacement: None,
                })
            };
            let Ok(paths) = serde_json::from_str::<std::collections::BTreeSet<String>>(text) else {
                issue(
                    format!(
                        "Job `{job}` needs a JSON array of workflow paths for `build-workflows`"
                    ),
                    bytes.clone(),
                );
                continue;
            };
            for target in paths {
                if !target.starts_with(".github/workflows/") || !inputs.filenames.contains(&target)
                {
                    let range = super::quoted_range(source, &bytes, &target)
                        .unwrap_or_else(|| bytes.clone());
                    issue(
                        format!("Job `{job}` lists missing docs workflow `{target}`"),
                        range,
                    );
                }
            }
        }
    }
    Ok(findings)
}
