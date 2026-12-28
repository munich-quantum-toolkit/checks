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

use super::{Analysis, Check, Finding, Fix, Rule, Workflow, location};
use crate::rules::presets::PATH;
use anyhow::Result;

pub const MISSING: Rule = rule!(
    "CI110",
    "missing-cmake-preset",
    Fix::Migration,
    Check::Workflow {
        configs: &[PATH],
        run: check,
    },
);

fn check(
    workflow: &Workflow,
    path: &str,
    inputs: &Analysis,
    skipped: &mut Vec<String>,
) -> Result<Vec<Finding>> {
    let source = &inputs.files[path];
    let mut findings = Vec::new();
    for (job, call) in &workflow.jobs {
        let Some((target, uses)) = call.cpp_workflow() else {
            continue;
        };
        let (input, names, lint) = match target {
            "linter" => (None, vec!["lint"], true),
            "coverage" => (None, vec!["coverage"], false),
            "tests-ubuntu" | "tests-windows" | "tests-macos" => {
                let Some((input, text)) = call
                    .with
                    .get("preset-name")
                    .and_then(|v| Some((v, v.value.as_str()?)))
                else {
                    findings.push(Finding {
                        code: MISSING.code,
                        severity: Default::default(),
                        primary: location(path, source, uses)?,
                        related: None,
                        message: format!("Job `{job}` needs a CMake preset name"),
                        help:
                            "Set `with.preset-name` to a visible configure, build and test preset"
                                .into(),
                        replacement: None,
                    });
                    continue;
                };
                let Some(names) = call.choices(text) else {
                    skipped.push(format!("CI110 dynamic preset-name at {path} (job {job})"));
                    continue;
                };
                (Some((input, text)), names, false)
            }
            _ => continue,
        };
        let presets = inputs.presets()?;
        let stages = presets.stages();
        for name in names {
            let missing: Vec<_> = stages
                .iter()
                .take(if lint { 1 } else { 3 })
                .filter(|(_, entries)| !entries.has(name))
                .map(|(stage, _)| *stage)
                .collect();
            if missing.is_empty() {
                continue;
            }
            if presets.includes_files() {
                skipped.push(format!(
                    "CI110 preset `{name}` may be included by {PATH} (job {job} at {path})"
                ));
                continue;
            }
            let (primary, replacement) = if let Some((input, text)) = input {
                let range = super::yaml_range(input, source)?;
                let edit = if !workflow.has_anchors && super::literal(&source[range.clone()], name)
                {
                    presets.spelling(name)
                } else {
                    None
                };
                (super::string_span(path, source, range, text), edit)
            } else {
                (location(path, source, uses)?, None)
            };
            findings.push(Finding {
                code: MISSING.code,
                severity: Default::default(),
                primary,
                related: None,
                message: format!(
                    "Job `{job}` needs preset `{name}` for {}",
                    missing.join(", ")
                ),
                help: format!("Use the same visible preset name in the workflow and `{PATH}`"),
                replacement,
            });
        }
    }
    Ok(findings)
}
