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

use super::{
    Analysis, Check, Finding, Fix, Rule, Span, Workflow, insert_before, location, yaml_range,
};
use crate::diagnostic::Severity;
use anyhow::Result;

pub const CHANGELOG: Rule = Rule {
    code: "CI111",
    name: "missing-release-changelog",
    explanation: include_str!("../../../docs/rules/CI111.md"),
    default: false,
    fix: Fix::None,
    check: Check::Workflow {
        configs: &["CHANGELOG.md"],
        run: |wf, path, inputs, _| check(wf, path, inputs, &CHANGELOG),
    },
};

pub const GUIDE: Rule = Rule {
    code: "CI112",
    name: "release-upgrade-guide",
    explanation: include_str!("../../../docs/rules/CI112.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Workflow {
        configs: &["UPGRADING.md"],
        run: |wf, path, inputs, _| check(wf, path, inputs, &GUIDE),
    },
};

fn check(wf: &Workflow, path: &str, inputs: &Analysis, rule: &Rule) -> Result<Vec<Finding>> {
    let source = &inputs.files[path];
    let guide = rule.code == GUIDE.code;
    let (file, option) = if guide {
        ("UPGRADING.md", "has-upgrade-guide")
    } else {
        ("CHANGELOG.md", "has-changelog")
    };
    let exists = inputs.files.contains_key(file);
    let mut findings = Vec::new();
    for (job, call) in &wf.jobs {
        let Some(uses) = call.calls("reusable-github-release.yml@") else {
            continue;
        };
        let args = &call.with;
        // The workflow returns generated notes immediately without a changelog.
        if args
            .has_changelog
            .as_ref()
            .is_some_and(|v| v.value.as_bool() != Some(true))
        {
            continue;
        }
        let flag = if guide {
            let input = args.has_upgrade_guide.as_ref();
            if input.is_some_and(|v| v.value.as_bool() != Some(true)) {
                continue;
            }
            input
        } else {
            args.has_changelog.as_ref()
        };
        let linked = !guide || flag.is_some();
        if exists == linked {
            continue;
        }
        let mut primary = location(path, source, uses)?;
        let mut replacement = None;
        let (severity, message, help) = if exists {
            if let Some(version) = &args.version {
                let (range, edit) = insert_before(
                    source,
                    yaml_range(version, source)?,
                    "version",
                    "has-upgrade-guide: true",
                    wf.has_anchors,
                );
                primary = Span::new(path, source, range);
                replacement = edit;
            }
            (
                Severity::Warning,
                format!("Job `{job}` omits the upgrade guide from its release notes"),
                "Set `has-upgrade-guide` to true to link it or explicitly opt out with false"
                    .into(),
            )
        } else {
            if let Some(flag) = flag {
                primary = Span::new(path, source, yaml_range(flag, source)?);
            }
            (
                Severity::Error,
                format!("Job `{job}` links to missing `{file}`"),
                format!("Add `{file}` or set `{option}: false` for this job"),
            )
        };
        findings.push(Finding {
            code: rule.code,
            severity,
            primary,
            related: None,
            message,
            help,
            replacement,
        });
    }
    Ok(findings)
}
