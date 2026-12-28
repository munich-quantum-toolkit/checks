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

use super::{Check, Finding, Fix, NoxFile, Project, Rule, Span, literal, sequence_arguments};
use crate::rules::package::{canonical, valid_name};

pub const SELECTOR: Rule = Rule {
    code: "NOX107",
    name: "unknown-sync-selector",
    explanation: include_str!("../../../docs/rules/NOX107.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Nox(|file, project, _| check(file, project)),
};

fn check(file: &NoxFile, project: &Project) -> Vec<Finding> {
    let source = file.source;
    if !source.contains("install_args") || project.get(&["tool", "uv", "workspace"]).is_some() {
        return vec![];
    }
    let Some((_, extras)) = project.extras() else {
        return vec![];
    };
    let mut findings = Vec::new();
    for (key, value) in sequence_arguments(file) {
        if key != "install_args" || !matches!(value.kind(), "tuple" | "list") {
            continue;
        }
        let Some(args) = value
            .named_children(&mut value.walk())
            .filter(|node| node.kind() != "comment")
            .map(|node| literal(node, source))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let mut flags = args
            .iter()
            .map(|arg| arg.split_once('=').map_or(*arg, |(flag, _)| flag));
        if flags.clone().any(|flag| {
            matches!(
                flag,
                "--package" | "--all-packages" | "--project" | "--directory" | "--script" | "--"
            )
        }) {
            continue;
        }
        let mixed = flags.any(|flag| {
            matches!(
                flag,
                "--all-extras" | "--all-groups" | "--only-group" | "--no-group" | "--no-extra"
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
            let replacement = match flag {
                "--extra" if !mixed && project.group(name).is_some() => Some("--group"),
                "--group" if !mixed && extras.iter().filter(|s| **s == key).count() == 1 => {
                    Some("--extra")
                }
                _ => None,
            }
            .map(str::to_owned);
            let token = if replacement.is_some() { flag } else { name };
            findings.push(Finding {
                code: SELECTOR.code,
                severity: Default::default(),
                primary: Span::new(
                    "noxfile.py",
                    source,
                    source.substr_range(token).unwrap().into(),
                ),
                related: None,
                message: format!("`uv sync` has no {kind} named `{name}` for `{flag}`"),
                help: "Use `--group` for dependency groups and `--extra` for optional dependencies"
                    .into(),
                replacement,
            });
        }
    }
    findings
}
