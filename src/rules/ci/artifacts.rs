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

use super::{Analysis, Check, Finding, Fix, Rule, Span, Workflow, insert_before, yaml_range};
use crate::rules::unquote;
use anyhow::Result;

pub(super) const ACTION: &str = "actions/upload-artifact@";
pub const RULE: Rule = rule!(
    "CI117",
    "missing-artifact-error",
    Fix::Migration,
    Check::Workflow {
        configs: &[],
        run: |wf, path, inputs, _| check(wf, path, inputs)
    },
);

fn check(wf: &Workflow, path: &str, inputs: &Analysis) -> Result<Vec<Finding>> {
    let source = &inputs.files[path];
    let mut findings = Vec::new();
    for step in wf.jobs.values().flat_map(|job| &job.steps) {
        if step.condition.is_some() || !step.uses(ACTION) {
            continue;
        }
        let Some(files) = step.input("path") else {
            continue;
        };
        let (range, replacement) = if let Some(option) = step.input("if-no-files-found") {
            if option.value == "error" {
                continue;
            }
            let range = yaml_range(option, source)?;
            let raw = &source[range.clone()];
            let edit = option
                .value
                .as_str()
                .filter(|&v| {
                    !wf.has_anchors && matches!(v, "warn" | "ignore") && unquote(raw) == Some(v)
                })
                .map(|v| raw.replace(v, "error"));
            (range, edit)
        } else {
            insert_before(
                source,
                yaml_range(files, source)?,
                "path",
                "if-no-files-found: error",
                wf.has_anchors,
            )
        };
        findings.push(Finding {
            code: RULE.code,
            primary: Span::new(path, source, range),
            message: "An artifact upload can succeed without producing any files".into(),
            help: "Set `if-no-files-found: error` on the upload step".into(),
            replacement,
            related: None,
            severity: Default::default(),
        });
    }
    Ok(findings)
}
