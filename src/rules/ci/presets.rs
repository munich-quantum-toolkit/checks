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

pub const MISSING: Rule = Rule {
    code: "CI110",
    name: "missing-cmake-preset",
    explanation: include_str!("../../../docs/rules/CI110.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Workflow {
        configs: &[PATH],
        run: check,
    },
};

fn check(
    workflow: &Workflow,
    path: &str,
    inputs: &Analysis,
    skipped: &mut Vec<String>,
) -> Result<Vec<Finding>> {
    let source = &inputs.files[path];
    let mut findings = Vec::new();
    for (job, call) in &workflow.jobs {
        let Some(uses) = &call.uses else {
            continue;
        };
        let Some((target, _)) = uses
            .value
            .strip_prefix(super::WORKFLOWS)
            .and_then(|s| s.split_once('@'))
        else {
            continue;
        };
        let (at, names, lint) = match target {
            "reusable-cpp-linter.yml" => (uses, vec!["lint"], true),
            "reusable-cpp-coverage.yml" => (uses, vec!["coverage"], false),
            "reusable-cpp-tests-ubuntu.yml"
            | "reusable-cpp-tests-windows.yml"
            | "reusable-cpp-tests-macos.yml" => {
                let Some(input) = &call.with.preset_name else {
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
                let Some(names) = call.choices(&input.value) else {
                    skipped.push(format!("CI110 dynamic preset-name at {path} (job {job})"));
                    continue;
                };
                (input, names, false)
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
            let primary = location(path, source, at)?;
            let replacement = if !workflow.has_anchors
                && at.value == name
                && super::literal(&source[super::yaml_range(at, source)?], name)
            {
                presets.spelling(name)
            } else {
                None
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
