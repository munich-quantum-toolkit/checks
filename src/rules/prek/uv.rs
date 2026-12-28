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

use super::{Analysis, Check, Finding, Fix, HOOK_CONFIGS, Hook, Rule, Span};
use crate::rules::{ci::yaml_range, package::UV_CONFIGS, unquote};
use anyhow::Result;

const REPO: &str = "https://github.com/astral-sh/uv-pre-commit";

pub const LOCK: Rule = rule!(
    "PREK104",
    "outdated-uv-lock-hook",
    Fix::Migration,
    Check::Configured {
        primary: &HOOK_CONFIGS,
        configs: UV_CONFIGS,
        run: check,
    },
);

fn project_lock(hook: &Hook) -> bool {
    hook.id.value == "uv-lock"
        && hook.entry.is_none()
        && matches!(hook.language.as_deref(), None | Some("python"))
        && !hook.args().any(|arg| {
            matches!(
                arg.split('=').next(),
                Some("--directory" | "--project" | "--no-config" | "--config-file" | "--script")
            )
        })
}

fn check(inputs: &Analysis) -> Result<Vec<Finding>> {
    let Some(path) = inputs.hook_config() else {
        return Ok(vec![]);
    };
    let source = &inputs.files[path];
    if !source.contains(REPO) {
        return Ok(vec![]);
    }
    let Some(floor) = inputs.uv_minimum()? else {
        return Ok(vec![]);
    };
    let minimum = floor.version;
    let hooks = inputs.hooks()?;
    let mut findings = Vec::new();
    for (i, repo) in hooks.repos.iter().enumerate() {
        let Some(rev) = &repo.rev else {
            continue;
        };
        if repo
            .repo
            .as_deref()
            .is_none_or(|url| url.trim_end_matches(".git") != REPO)
            || !repo.hooks.iter().any(project_lock)
            || !floor.excludes(&rev.value)
        {
            continue;
        }
        let range = if let Some(repos) = inputs.toml_repos(path)? {
            let Some(span) = repos.get(i).and_then(|repo| repo.get("rev")?.span()) else {
                continue;
            };
            span
        } else {
            yaml_range(rev, source)?
        };
        let raw = &source[range.clone()];
        let replacement = (!hooks.has_anchors && unquote(raw) == Some(&rev.value))
            .then(|| raw.replace(&rev.value, minimum));
        findings.push(Finding {
            code: LOCK.code,
            severity: Default::default(),
            primary: Span::new(path, source, range),
            related: floor.location(inputs),
            message: format!(
                "`uv-lock` runs uv {} below the required {minimum}",
                rev.value
            ),
            help: "Update uv-pre-commit to a published tag that meets the project minimum".into(),
            replacement,
        });
    }
    Ok(findings)
}
