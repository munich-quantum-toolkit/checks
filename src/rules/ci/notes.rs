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
    Analysis, Check, Fix, Rule, Source, Violation, Workflow, insert_before, location, yaml_range,
};
use anyhow::Result;

pub const CHANGELOG: Rule = rule!(
    "CI111",
    "missing-release-changelog",
    Fix::None,
    Check::Workflow {
        configs: &["CHANGELOG.md"],
        run: |wf, file, inputs, _| check(wf, file, inputs, &CHANGELOG),
    },
);

pub const GUIDE: Rule = rule!(
    "CI112",
    "release-upgrade-guide",
    Fix::Migration,
    Check::Workflow {
        configs: &["UPGRADING.md"],
        run: |wf, file, inputs, _| check(wf, file, inputs, &GUIDE),
    },
);

fn check(wf: &Workflow, file: &Source, inputs: &Analysis, rule: &Rule) -> Result<Vec<Violation>> {
    let source = file.text;
    let guide = rule.code == GUIDE.code;
    let (document, option) = if guide {
        ("UPGRADING.md", "has-upgrade-guide")
    } else {
        ("CHANGELOG.md", "has-changelog")
    };
    let exists = inputs.files.contains_key(document);
    let mut findings = Vec::new();
    for (job, call) in &wf.jobs {
        let Some(uses) = call.calls("reusable-github-release.yml@") else {
            continue;
        };
        let args = &call.with;
        // The workflow returns generated notes immediately without a changelog.
        if args
            .get("has-changelog")
            .is_some_and(|v| v.value.as_bool() != Some(true))
        {
            continue;
        }
        let flag = if guide {
            let input = args.get("has-upgrade-guide");
            if input.is_some_and(|v| v.value.as_bool() != Some(true)) {
                continue;
            }
            input
        } else {
            args.get("has-changelog")
        };
        let linked = !guide || flag.is_some();
        if exists == linked {
            continue;
        }
        let mut primary = location(file, uses)?;
        let mut replacement = None;
        let (message, help) = if exists {
            if let Some(version) = args.get("version") {
                let (range, edit) = insert_before(
                    source,
                    yaml_range(version, source)?,
                    "version",
                    "has-upgrade-guide: true",
                    wf.has_anchors,
                );
                primary = file.span(range);
                replacement = edit;
            }
            (
                format!("Job `{job}` omits the upgrade guide from its release notes"),
                "Set `has-upgrade-guide` to true to link it or explicitly opt out with false"
                    .into(),
            )
        } else {
            if let Some(flag) = flag {
                primary = file.span(yaml_range(flag, source)?);
            }
            (
                format!("Job `{job}` links to missing `{document}`"),
                format!("Add `{document}` or set `{option}: false` for this job"),
            )
        };
        findings.push(Violation {
            primary,
            related: None,
            message,
            help,
            replacement,
        });
    }
    Ok(findings)
}
