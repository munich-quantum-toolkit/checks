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

use super::{Analysis, Check, Finding, Fix, HOOK_CONFIGS, Rule, Span};
use crate::rules::{ci::yaml_range, lint, tools::PREK, unquote, version_triplet};
use anyhow::Result;

pub const RULE: Rule = rule!(
    "PREK109",
    "minimum-prek-version",
    Fix::Migration,
    Check::Configured {
        primary: &HOOK_CONFIGS,
        configs: &[],
        run: check,
    },
);

const KEY: &str = "minimum_prek_version";

fn check(inputs: &Analysis) -> Result<Vec<Finding>> {
    let Some(path) = inputs.hook_config() else {
        return Ok(vec![]);
    };
    let hooks = inputs.hooks()?;
    if hooks.repos.is_empty() {
        return Ok(vec![]);
    }
    let source = &inputs.files[path];
    let toml = path.ends_with(".toml");
    let (range, replacement) = if let Some(setting) = &hooks.minimum_prek_version {
        let version = setting.value.as_str().unwrap_or_default();
        let release = version.split('+').next().unwrap();
        let (base, pre) = release.split_once('-').unwrap_or((release, ""));
        let parsed = version_triplet(base);
        let floor = version_triplet(PREK).unwrap();
        if parsed.is_some_and(|v| v > floor || (v == floor && pre.is_empty())) {
            return Ok(vec![]);
        }
        let range = if toml {
            inputs
                .toml(path)?
                .tool_config(path, "prek")
                .and_then(|root| root.get(KEY)?.span())
                .unwrap_or_default()
        } else {
            yaml_range(setting, source)?
        };
        let edit = (!hooks.has_anchors
            && parsed.is_some()
            && unquote(&source[range.clone()]) == Some(version))
        .then(|| format!("\"{PREK}\""));
        (range, edit)
    } else if toml {
        lint::missing(
            path,
            inputs.toml(path)?,
            "prek",
            None,
            &format!("{KEY} = \"{PREK}\""),
        )
        .unwrap_or_default()
    } else {
        let line = source
            .lines()
            .find(|line| !line.trim().is_empty() && !line.starts_with('#') && *line != "---")
            .unwrap_or_default();
        let start = source.substr_range(line).map_or(0, |r| r.start);
        let nl = lint::newline(source);
        let edit = (!hooks.has_anchors
            && !source.contains(KEY)
            && line.starts_with(|c: char| c.is_ascii_alphabetic()))
        .then(|| format!("{KEY}: \"{PREK}\"{nl}{nl}"));
        (start..start, edit)
    };
    Ok(vec![Finding {
        code: RULE.code,
        severity: Default::default(),
        primary: Span::new(path, source, range),
        related: None,
        message: format!("The hook configuration must require prek {PREK} or newer"),
        help: format!("Set `{KEY}` to at least `{PREK}` and upgrade local prek installations"),
        replacement,
    }])
}
