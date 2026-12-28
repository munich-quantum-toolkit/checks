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
use anyhow::{Context, Result};
use serde::Deserialize;

const PATH: &str = "CMakePresets.json";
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

#[derive(Deserialize)]
struct Preset {
    name: String,
    #[serde(default)]
    hidden: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Presets {
    configure_presets: Vec<Preset>,
    build_presets: Vec<Preset>,
    test_presets: Vec<Preset>,
    include: Vec<String>,
}

impl Presets {
    fn spelling(&self, name: &str) -> Option<String> {
        let mut common = None;
        for entries in [
            &self.configure_presets,
            &self.build_presets,
            &self.test_presets,
        ] {
            let mut matches = entries
                .iter()
                .filter(|p| !p.hidden && p.name.eq_ignore_ascii_case(name));
            let candidate = matches.next()?.name.as_str();
            if matches.next().is_some() || common.is_some_and(|s| s != candidate) {
                return None;
            }
            common = Some(candidate);
        }
        common.map(str::to_owned)
    }
}

fn check(
    workflow: &Workflow,
    path: &str,
    inputs: &Analysis,
    skipped: &mut Vec<String>,
) -> Result<Vec<Finding>> {
    let source = &inputs.files[path];
    let mut findings = Vec::new();
    let mut file = None;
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
        let presets: &Presets = match &file {
            Some(p) => p,
            None => file.insert(
                inputs
                    .files
                    .get(PATH)
                    .map(|s| serde_json::from_str(s).context(PATH))
                    .transpose()?
                    .unwrap_or_default(),
            ),
        };
        let stages = [
            ("configure", &presets.configure_presets),
            ("build", &presets.build_presets),
            ("test", &presets.test_presets),
        ];
        for name in names {
            let missing: Vec<_> = stages
                .iter()
                .take(if lint { 1 } else { 3 })
                .filter(|(_, entries)| !entries.iter().any(|p| !p.hidden && p.name == name))
                .map(|(stage, _)| *stage)
                .collect();
            if missing.is_empty() {
                continue;
            }
            if !presets.include.is_empty() {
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
