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
use serde_json::Value;
use std::ops::Range;

pub const REDUNDANT: Rule = rule!(
    "CI115",
    "redundant-cpp-workflow-input",
    Fix::Safe,
    Check::Workflow {
        configs: &[],
        run: |wf, path, inputs, _| check(wf, path, inputs),
    },
);

fn inherited(workflow: &str, key: &str, value: &Value) -> bool {
    let tests = matches!(workflow, "tests-ubuntu" | "tests-windows" | "tests-macos");
    let build = tests || matches!(workflow, "coverage" | "linter");
    match (workflow, key) {
        ("linter", "clang-version") => value == 23,
        ("linter", "files-changed-only") => value == true,
        ("linter", "cpp-linter-extra-args") => value == "-std=c++20",
        ("linter", "build-project" | "setup-python") => value == false,
        ("linter", "build-target" | "install-pkgs" | "cpp-linter-ignore-extra") => value == "",
        ("tests-macos", "runs-on") => value == "macos-latest",
        ("tests-windows", "runs-on") => value == "windows-latest",
        ("tests-ubuntu" | "install-tests" | "packaging", "runs-on") => value == "ubuntu-26.04",
        ("tests-ubuntu" | "coverage" | "install-tests" | "linter", "apt-packages")
        | ("tests-macos", "brew-packages") => value == "",
        (_, "run-on-draft") if tests => value == true,
        (_, "use-sccache-gha") if build || workflow == "install-tests" => value == true,
        (_, "fetch-depth") if build || workflow == "install-tests" => value == 1,
        (_, "setup-z3" | "setup-mlir") if build => value == false,
        (_, "llvm-version") if build => value == "23.1.2",
        (_, "z3-version") if build => value == "4.13.4",
        _ => false,
    }
}

fn whole_line(source: &str, span: &Range<usize>, key: &str) -> Option<Range<usize>> {
    let start = source[..span.start].rfind('\n')? + 1;
    let end = source[span.end..]
        .find('\n')
        .map_or(source.len(), |i| span.end + i + 1);
    let name = source[start..span.start]
        .trim()
        .strip_suffix(':')?
        .trim_end();
    (super::literal(name, key)
        && !source[span.clone()].contains(['\r', '\n'])
        && source[span.end..end].trim().is_empty())
    .then_some(start..end)
}

fn check(wf: &Workflow, path: &str, inputs: &Analysis) -> Result<Vec<Finding>> {
    let source = &inputs.files[path];
    let mut findings = Vec::new();
    for (job, call) in &wf.jobs {
        let Some((workflow, uses)) = call.cpp_workflow() else {
            continue;
        };
        // Changing a different release's inputs can change its behavior.
        if !matches!(
            uses.value.rsplit_once('@'),
            Some((_, super::MINIMUM | super::PIN))
        ) {
            continue;
        }
        let start = findings.len();
        for (key, input) in &call.with {
            if !inherited(workflow, key, &input.value) {
                continue;
            }
            let span = yaml_range(input, source)?;
            let line = whole_line(source, &span, key).filter(|_| !wf.has_anchors);
            let replacement = line.is_some().then(String::new);
            findings.push(Finding {
                code: REDUNDANT.code,
                severity: Default::default(),
                primary: Span::new(path, source, line.unwrap_or(span)),
                related: None,
                message: format!(
                    "Job `{job}` repeats the MQT Workflows {} default for `{key}`",
                    super::MINIMUM
                ),
                help: format!(
                    "Remove `{key}` to inherit `{}` and future updates",
                    input.value
                ),
                replacement,
            });
        }
        let group = &mut findings[start..];
        if group.len() == call.with.len()
            && group.iter().all(|f| f.replacement.is_some())
            && let Some(first) = group.iter_mut().min_by_key(|f| f.primary.bytes.start)
        {
            // Deleting every input must also remove the empty mapping.
            let before = source[..first.primary.bytes.start].trim_end();
            let start = before.rfind('\n').map_or(0, |i| i + 1);
            if before[start..].trim_start() == "with:" {
                first.primary = Span::new(path, source, start..first.primary.bytes.end);
            } else {
                first.replacement = None;
            }
        }
    }
    Ok(findings)
}
