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
use crate::rules::{
    Project, ci::yaml_range, lint::config, package::PATH, unquote, version_triplet,
};
use anyhow::{Context, Result};

const CONFIGS: &[&str] = &["uv.toml", PATH];
const REPO: &str = "https://github.com/astral-sh/uv-pre-commit";

pub const LOCK: Rule = Rule {
    code: "PREK104",
    name: "outdated-uv-lock-hook",
    explanation: include_str!("../../../docs/rules/PREK104.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Configured {
        primary: &HOOK_CONFIGS,
        configs: CONFIGS,
        run: check,
    },
};

fn project_lock(hook: &Hook) -> bool {
    hook.id.value == "uv-lock"
        && hook.entry.is_none()
        && matches!(hook.language.as_deref(), None | Some("python"))
        && !hook.args.iter().any(|arg| {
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
    let Some(&metadata) = CONFIGS.iter().find(|p| inputs.files.contains_key(**p)) else {
        return Ok(vec![]);
    };
    let project = if metadata == PATH {
        inputs.project()?
    } else {
        &Project::parse(&inputs.files[metadata]).context(metadata)?
    };
    let Some(requirement) = config(project, metadata, "uv").and_then(|t| t.get("required-version"))
    else {
        return Ok(vec![]);
    };
    let Some(minimum) = requirement
        .as_str()
        .and_then(|s| s.trim().strip_prefix(">="))
        .map(str::trim)
    else {
        return Ok(vec![]);
    };
    let Some(floor) = version_triplet(minimum) else {
        return Ok(vec![]);
    };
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
            || !version_triplet(&rev.value).is_some_and(|pin| pin < floor)
        {
            continue;
        }
        let range = if path.ends_with(".toml") {
            let doc = Project::parse(source)?;
            let Some(span) = config(&doc, path, "prek")
                .and_then(|root| root.get("repos")?.get(i)?.get("rev")?.span())
            else {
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
            related: requirement
                .span()
                .map(|span| Span::new(metadata, &inputs.files[metadata], span)),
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
