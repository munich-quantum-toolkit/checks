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

use crate::diagnostic::Severity;
use crate::rules::{RULES, Rule};
use anyhow::{Context, Result, ensure};
use globset::{Glob, GlobMatcher};
use schemars::JsonSchema;
use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Config {
    pub select: Option<Vec<String>>,
    pub ignore: Vec<String>,
    pub exclude: Vec<String>,
    pub severity: BTreeMap<String, Severity>,
    pub per_file_ignores: BTreeMap<String, Vec<String>>,
}

pub(crate) fn tool_section(source: &str, name: &str) -> Result<Option<toml::Value>> {
    let mut project: toml::Table = toml::from_str(source)?;
    let tools = project.get_mut("tool").and_then(toml::Value::as_table_mut);
    Ok(tools.and_then(|table| table.remove(name)))
}

impl Config {
    pub fn load() -> Result<Self> {
        let standalone = Path::new("mqt-checks.toml");
        let project = Path::new("pyproject.toml");
        let mut config = None;
        if project.try_exists()? {
            let text = fs::read_to_string(project)?;
            config = tool_section(&text, "mqt-checks").context("invalid pyproject.toml")?;
        }
        if standalone.try_exists()? {
            ensure!(config.is_none(), "Configure MQT Checks in one file only");
            return toml::from_str(&fs::read_to_string(standalone)?)
                .context("invalid mqt-checks.toml");
        }
        match config {
            Some(value) => value.try_into().context("invalid [tool.mqt-checks]"),
            None => Ok(Self::default()),
        }
    }
}

pub struct Settings {
    pub rules: Vec<&'static Rule>,
    pub severity: BTreeMap<String, Severity>,
    excluded: Vec<GlobMatcher>,
    ignored: Vec<(GlobMatcher, Vec<String>)>,
}

fn pattern(s: &str) -> Result<GlobMatcher> {
    Ok(Glob::new(s)?.compile_matcher())
}

impl Settings {
    pub fn resolve(config: Config, cli: Vec<String>) -> Result<Self> {
        for s in cli
            .iter()
            .chain(config.select.iter().flatten())
            .chain(&config.ignore)
            .chain(config.per_file_ignores.values().flatten())
        {
            ensure!(
                RULES.iter().any(|r| r.matches(s)),
                "Unknown rule or category {s:?}"
            );
        }
        for key in config.severity.keys() {
            ensure!(
                RULES.iter().any(|r| r.code == key),
                "Unknown severity rule {key:?}"
            );
        }
        let select = if cli.is_empty() {
            config.select
        } else {
            Some(cli)
        };
        let rules = RULES
            .iter()
            .filter(|rule| {
                select.as_ref().map_or(rule.default, |values| {
                    values.iter().any(|s| rule.matches(s))
                }) && !config.ignore.iter().any(|s| rule.matches(s))
            })
            .collect();
        let excluded = config
            .exclude
            .iter()
            .map(|s| pattern(s))
            .collect::<Result<_>>()?;
        let ignored = config
            .per_file_ignores
            .into_iter()
            .map(|(p, v)| Ok((pattern(&p)?, v)))
            .collect::<Result<_>>()?;
        Ok(Self {
            rules,
            severity: config.severity,
            excluded,
            ignored,
        })
    }

    pub fn allows(&self, rule: &Rule, path: &str) -> bool {
        !self.excluded.iter().any(|g| g.is_match(path))
            && !self
                .ignored
                .iter()
                .any(|(g, ids)| g.is_match(path) && ids.iter().any(|s| rule.matches(s)))
    }
}
