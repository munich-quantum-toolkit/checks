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

use super::{Analysis, Check, Finding, Fix, HOOK_CONFIGS, Hook, Rule, Span, runs_at};
use crate::rules::{lint, package::PATH};
use anyhow::Result;
use toml_edit::Item;

const INPUTS: &[&str] = &[
    ".rumdl.toml",
    "rumdl.toml",
    ".config/rumdl.toml",
    PATH,
    "CHANGELOG.md",
    "UPGRADING.md",
    "README.md",
];

pub const RULE: Rule = rule!(
    "PREK107",
    "rumdl-reference-checks",
    Fix::Migration,
    Check::Configured {
        primary: INPUTS,
        configs: &HOOK_CONFIGS,
        run: check
    },
);

fn checks_markdown(hook: &Hook, defaults: &[String]) -> bool {
    let stages = if hook.stages.is_empty() {
        defaults
    } else {
        &hook.stages
    };
    hook.id.value == "rumdl"
        && runs_at(stages, "pre-commit")
        && hook.accepts("markdown")
        && !hook.args().any(|arg| {
            let flag = arg.split('=').next().unwrap();
            ["-c", "-d", "-e"]
                .iter()
                .any(|short| flag.starts_with(short))
                || [
                    "--config",
                    "--isolated",
                    "--no-config",
                    "--enable",
                    "--rules",
                    "--disable",
                    "--extend-disable",
                    "--only-code-block-tools",
                ]
                .contains(&flag)
        })
}

fn disabled(root: &Item, rule: Option<&Item>) -> bool {
    let all_or_rule = |s: &str| {
        ["all", "MD052", "reference-links-images"]
            .iter()
            .any(|id| id.eq_ignore_ascii_case(s))
    };
    let global = |k: &str| root.get("global")?.get(k)?.as_array();
    let listed =
        |k: &str| global(k).is_some_and(|a| a.iter().filter_map(|s| s.as_str()).any(all_or_rule));
    let enabled = rule
        .and_then(|table| table.get("enabled"))
        .and_then(Item::as_bool);
    enabled == Some(false)
        || listed("disable")
        || listed("extend-disable")
        || (enabled != Some(true)
            && global("enable").is_some()
            && !listed("enable")
            && !listed("extend-enable"))
}

fn check(inputs: &Analysis) -> Result<Vec<Finding>> {
    let (path, source) = INPUTS
        .iter()
        .find_map(|&p| inputs.files.get_key_value(p))
        .unwrap();
    let finding = |range, message: &str, help: &str, replacement| {
        vec![Finding {
            code: RULE.code,
            severity: Default::default(),
            message: message.into(),
            primary: Span::new(path, source, range),
            related: None,
            help: help.into(),
            replacement,
        }]
    };
    let hooks = inputs.hooks()?;
    if !hooks
        .repos
        .iter()
        .flat_map(|repo| &repo.hooks)
        .any(|hook| checks_markdown(hook, &hooks.default_stages))
    {
        return Ok(finding(
            0..0,
            "Expected a rumdl check hook that uses the shared Markdown configuration",
            "Run `rumdl` at pre-commit with the repository's rule selection",
            None,
        ));
    }
    let project = path
        .ends_with(".toml")
        .then(|| inputs.toml(path))
        .transpose()?;
    let Some((project, root)) = project.and_then(|p| Some((p, p.tool_config(path, "rumdl")?)))
    else {
        return Ok(finding(
            0..0,
            "Missing rumdl configuration for Markdown references",
            "Enable `MD052.shortcut-syntax` in `.rumdl.toml`",
            None,
        ));
    };
    let section = root.get("MD052");
    if disabled(root, section) {
        return Ok(finding(
            section.and_then(Item::span).unwrap_or_default(),
            "rumdl excludes MD052 or has conflicting rule selectors",
            "Enable MD052 and remove explicit exclusions for that rule",
            None,
        ));
    }
    let (range, replacement) = if let Some(option) = section.and_then(|t| {
        t.get("shortcut-syntax")
            .or_else(|| t.get("shortcut_syntax"))
    }) {
        if option.as_bool() == Some(true) {
            return Ok(vec![]);
        }
        (
            option.span().unwrap_or_default(),
            option.is_bool().then(|| "true".into()),
        )
    } else {
        lint::missing(
            path,
            project,
            "rumdl",
            Some("MD052"),
            "shortcut-syntax = true",
        )
        .unwrap_or_default()
    };
    Ok(finding(
        range,
        "rumdl skips shortcut references such as `[#42]`",
        "Set `shortcut-syntax = true` under `[MD052]`",
        replacement,
    ))
}
