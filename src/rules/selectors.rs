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
    Project, Rule, nox,
    package::{canonical, valid_name},
};
use crate::diagnostic::{Finding, Span};

/// Arguments are literal slices of the original source so only the flag is replaced.
pub(super) fn check(
    rule: &Rule,
    path: &str,
    source: &str,
    args: &[&str],
    project: &Project,
) -> Vec<Finding> {
    let Some((_, extras)) = project.extras() else {
        return vec![];
    };
    if project.get(&["tool", "uv", "workspace"]).is_some() {
        return vec![];
    }
    let command = if rule.code == nox::SELECTOR.code {
        "uv sync"
    } else {
        "uv check"
    };
    let mut findings = Vec::new();
    let mut flags = args
        .iter()
        .map(|arg| arg.split_once('=').map_or(*arg, |(flag, _)| flag));
    if flags.clone().any(|flag| {
        matches!(
            flag,
            "--no-project"
                | "--package"
                | "--all-packages"
                | "--project"
                | "--directory"
                | "--script"
                | "--"
        )
    }) {
        return vec![];
    }
    let mixed = flags.any(|flag| {
        matches!(
            flag,
            "--only-dev"
                | "--all-extras"
                | "--all-groups"
                | "--only-group"
                | "--no-group"
                | "--no-extra"
        )
    });
    for (i, arg) in args.iter().enumerate() {
        let (flag, name) = arg
            .split_once('=')
            .unwrap_or((arg, args.get(i + 1).copied().unwrap_or_default()));
        if !valid_name(name) {
            continue;
        }
        let key = canonical(name);
        let kind = match flag {
            "--extra" | "--no-extra" if !extras.contains(&key) => "extra",
            "--group" | "--only-group" | "--no-group"
                if !project.has_group(name)
                    && !(key == "dev"
                        && project.get(&["tool", "uv", "dev-dependencies"]).is_some()) =>
            {
                "dependency group"
            }
            _ => continue,
        };
        let excluded = key == "dev" && args.contains(&"--no-dev");
        let replacement = match flag {
            "--extra" if !mixed && !excluded && project.group(name).is_some() => Some("--group"),
            "--group" if !mixed && extras.iter().filter(|s| **s == key).count() == 1 => {
                Some("--extra")
            }
            _ => None,
        }
        .map(str::to_owned);
        let token = if replacement.is_some() { flag } else { name };
        findings.push(Finding {
            code: rule.code,
            severity: Default::default(),
            primary: Span::new(path, source, source.substr_range(token).unwrap().into()),
            related: None,
            message: format!("`{command}` has no {kind} named `{name}` for `{flag}`"),
            help: "Use `--group` for dependency groups and `--extra` for optional dependencies"
                .into(),
            replacement,
        });
    }
    findings
}
