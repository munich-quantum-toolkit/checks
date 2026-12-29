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

use super::{Analysis, Check, Finding, Fix, HOOK_CONFIGS, Hook, Rule, Span, Value};
use crate::rules::{ci::yaml_range, package::PATH};
use anyhow::Result;
use globset::Glob;
use regex::Regex;

const STORE: &str = "https://github.com/henryiii/validate-pyproject-schema-store";

pub const RULE: Rule = rule!(
    "PREK108",
    "validate-pyproject-hook",
    Fix::None,
    Check::Configured {
        primary: &HOOK_CONFIGS,
        configs: &[PATH],
        run: check,
    },
);

fn matches(filter: &Value) -> Option<bool> {
    if let Some(pattern) = filter.as_str() {
        return Some(Regex::new(pattern).ok()?.is_match(PATH));
    }
    let glob = filter.get("glob")?;
    let patterns = glob
        .as_array()
        .map_or(std::slice::from_ref(glob), Vec::as_slice);
    for pattern in patterns {
        if Glob::new(pattern.as_str()?)
            .ok()?
            .compile_matcher()
            .is_match(PATH)
        {
            return Some(true);
        }
    }
    Some(false)
}

fn includes(files: Option<&Value>, exclude: Option<&Value>) -> bool {
    files.is_none_or(|v| matches(v) == Some(true))
        && exclude.is_none_or(|v| matches(v) == Some(false))
}

fn validates(hook: &Hook, defaults: &[String]) -> bool {
    hook.at_commit(defaults)
        && hook.matches_type("toml")
        && hook.pass_filenames.as_ref().is_none_or(|v| v.value)
        && matches!(hook.entry.as_deref(), None | Some("validate-pyproject"))
        && matches!(hook.language.as_deref(), None | Some("python"))
        && !hook
            .args()
            .any(|a| matches!(a, "-h" | "--help" | "-V" | "--version"))
        && hook.additional_dependencies.as_ref().is_none_or(|deps| {
            deps.iter()
                .any(|s| s.starts_with("validate-pyproject[all]"))
        })
        && includes(hook.files.as_ref(), hook.exclude.as_ref())
}

fn check(inputs: &Analysis) -> Result<Vec<Finding>> {
    if !inputs.files.contains_key(PATH) {
        return Ok(vec![]);
    }
    let path = inputs.hook_config().unwrap();
    let source = &inputs.files[path];
    let hooks = inputs.hooks()?;
    let repos = inputs.toml_repos(path)?;
    let global = includes(hooks.files.as_ref(), hooks.exclude.as_ref());
    let mut range = None;
    for (i, repo) in hooks.repos.iter().enumerate() {
        for (j, hook) in repo.hooks.iter().enumerate() {
            if hook.id.value != "validate-pyproject" {
                continue;
            }
            if global
                && repo
                    .repo
                    .as_deref()
                    .is_some_and(|url| url.trim_end_matches(".git") == STORE)
                && validates(hook, &hooks.default_stages)
            {
                return Ok(vec![]);
            }
            range = if let Some(repos) = repos {
                repos
                    .get(i)
                    .and_then(|r| r.get("hooks")?.get(j)?.get("id")?.span())
            } else {
                Some(yaml_range(&hook.id, source)?)
            };
        }
    }
    Ok(vec![Finding {
        code: RULE.code,
        severity: Default::default(),
        primary: Span::new(path, source, range.unwrap_or_default()),
        related: None,
        message: "Expected the shared `validate-pyproject` hook to check `pyproject.toml`".into(),
        help: "Run the schema-store hook at pre-commit with its default dependencies and file selection".into(),
        replacement: None,
    }])
}
