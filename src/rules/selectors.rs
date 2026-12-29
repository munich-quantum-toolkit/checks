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
    Project, Rule,
    package::{PATH, canonical, unique, valid_name},
    unquote,
};
use crate::diagnostic::{Finding, Span};

pub(super) fn candidate(text: &str) -> bool {
    [
        "--group",
        "--only-group",
        "--no-group",
        "--extra",
        "--no-extra",
    ]
    .iter()
    .any(|flag| text.contains(flag))
}

fn command(line: &str) -> Option<(&str, Vec<&str>)> {
    let line = line.trim();
    let line = line.strip_prefix("$ ").unwrap_or(line);
    let command = [
        "uv run",
        "uv sync",
        "uv export",
        "uv check",
        "uv pip install",
        "pip install",
        "pip3 install",
        "python -m pip install",
        "python3 -m pip install",
    ]
    .into_iter()
    .find(|&cmd| {
        line.strip_prefix(cmd)
            .is_some_and(|tail| tail.starts_with(char::is_whitespace))
    })?;
    let mut args = Vec::new();
    let mut value = false;
    for raw in line[command.len()..].split_ascii_whitespace() {
        if raw.starts_with('#') || raw == "--" {
            break;
        }
        let word = unquote(raw)?;
        // Only uv run delegates the rest of the line to another command.
        if command == "uv run"
            && !value
            && (!word.starts_with('-') || matches!(word, "-m" | "--module" | "-"))
        {
            break;
        }
        value = matches!(
            word,
            "--python"
                | "-p"
                | "--with"
                | "-w"
                | "--with-editable"
                | "--with-requirements"
                | "--env-file"
                | "--group"
                | "--only-group"
                | "--no-group"
                | "--extra"
                | "--no-extra"
        );
        if word.contains(['$', '`', '\\', ';', '|', '&', '<', '>', '\'', '"']) {
            return None;
        }
        args.push(word);
    }
    Some((command, args))
}

pub(super) fn shell(
    rule: &Rule,
    path: &str,
    source: &str,
    line: &str,
    project: &Project,
) -> Vec<Finding> {
    if candidate(line)
        && let Some((command, args)) = command(line)
    {
        return check(rule, path, source, command, &args, project);
    }
    vec![]
}

/// Keep source slices so a flag and its value can share one edit without reformatting.
pub(super) fn check(
    rule: &Rule,
    path: &str,
    source: &str,
    command: &str,
    args: &[&str],
    project: &Project,
) -> Vec<Finding> {
    let extras = project.extras().map(|(_, names)| names);
    if project.get(&["tool", "uv", "workspace"]).is_some() {
        return vec![];
    }
    let pip = command.ends_with("install");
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
                | "-s"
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
        if !valid_name(name) || (pip && flag != "--group") {
            continue;
        }
        let key = canonical(name);
        let (kind, expected, other) = match flag {
            "--extra" | "--no-extra" => ("extra", extras, Some(&project.groups)),
            "--group" | "--only-group" | "--no-group" => {
                ("dependency group", Some(&project.groups), extras)
            }
            _ => continue,
        };
        let Some(expected) = expected else { continue };
        let range = |token| source.substr_range(token).unwrap();
        if expected.contains_key(&key) {
            findings.extend(project.spelling(rule, expected, name, || {
                Span::new(path, source, range(name).into())
            }));
            continue;
        }
        let dev = key == "dev";
        if flag.ends_with("group")
            && dev
            && project.get(&["tool", "uv", "dev-dependencies"]).is_some()
        {
            continue;
        }
        let alternate = other.and_then(|table| unique(table, name));
        let switch = match flag {
            "--extra" if !(dev && args.contains(&"--no-dev")) && project.group(name).is_some() => {
                Some("--group")
            }
            "--group" if !pip => Some("--extra"),
            _ => None,
        };
        let mut bytes = range(name);
        let mut replacement = None;
        if !mixed && let (Some(declaration), Some(switch)) = (alternate, switch) {
            let option = range(flag);
            if declaration.get() == name {
                bytes = option;
                replacement = Some(switch.to_owned());
            } else if let Some(between) = source.get(option.end..bytes.start) {
                bytes.start = option.start;
                replacement = Some(format!("{switch}{between}{}", declaration.get()));
            }
        }
        findings.push(Finding {
            code: rule.code,
            severity: Default::default(),
            primary: Span::new(path, source, bytes.into()),
            related: alternate
                .and_then(|key| key.span())
                .map(|r| Span::new(PATH, project.doc.raw(), r)),
            message: format!("`{command}` has no {kind} named `{name}` for `{flag}`"),
            help: if pip {
                "Choose a group declared in `dependency-groups`".into()
            } else {
                "Use `--group` for dependency groups and `--extra` for optional dependencies".into()
            },
            replacement,
        });
    }
    findings
}
