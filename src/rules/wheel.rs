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
    Check, Fix, Project, Rule,
    package::{PATH, valid_name},
};
use crate::diagnostic::{Finding, Span};
use toml_edit::{Item, TableLike, Value};

pub const WHEEL_PROJECT: Rule = rule!(
    "PKG118",
    "implicit-wheel-build-project",
    Fix::Migration,
    Check::Project(|project| {
        let mut findings = Vec::new();
        project.wheel_values("before-build", |value| {
            let (Some(command), Some(span)) = (project.literal(value), value.span()) else {
                return;
            };
            let Some(GroupInstall { project: false, .. }) = install_groups(command) else {
                return;
            };
            let Some((prefix, flags)) = command.split_once("--") else {
                return;
            };
            // A TOML literal keeps shell quotes visible to the other group checks.
            let replacement = (!command.contains('\''))
                .then(|| format!("'{prefix}--project \"{{package}}\" --{flags}'"));
            findings.push(Finding {
                code: WHEEL_PROJECT.code,
                severity: Default::default(),
                primary: Span::new(PATH, project.doc.raw(), span),
                related: project.group_table(),
                message: "`before-build` resolves uv groups from the working directory".into(),
                help: "Use `--project \"{package}\"` to read groups from the package being built"
                    .into(),
                replacement,
            });
        });
        findings
    }),
);

pub const TEST_GROUPS: Rule = rule!(
    "PKG119",
    "wheel-test-group-install",
    Fix::Migration,
    Check::Project(test_groups),
);

fn test_groups(project: &Project) -> Vec<Finding> {
    let source = project.doc.raw();
    let mut findings = Vec::new();
    let mut manual = false;
    project.wheel_tables(|table| {
        let options = ["before-test", "test-groups"];
        manual |= table.contains_key("test-groups")
            || table
                .get("inherit")
                .is_some_and(|item| options.iter().any(|key| item.get(*key).is_some()));
        let Some(value) = table.get("before-test").and_then(Item::as_value) else {
            return;
        };
        let command = value
            .as_array()
            .filter(|list| list.len() == 1)
            .and_then(|list| list.get(0))
            .unwrap_or(value);
        let Some(GroupInstall {
            groups,
            project: false,
            only_binary,
        }) = project.literal(command).and_then(install_groups)
        else {
            manual = true;
            return;
        };
        let (Some(key), Some(span)) = (
            table.key("before-test").and_then(|k| k.span()),
            value.span(),
        ) else {
            manual = true;
            return;
        };
        manual |= only_binary
            || source[span.clone()].contains('#')
            || groups.iter().any(|name| project.group(name).is_none());
        findings.push(Finding {
            code: TEST_GROUPS.code,
            primary: Span::new(PATH, source, key.start..span.end),
            severity: Default::default(),
            related: project.group_table(),
            message: "`before-test` installs dependency groups through the shell".into(),
            help: "Use `test-groups` and review any platform-specific installer options".into(),
            replacement: Some(format!("test-groups = [ \"{}\" ]", groups.join("\", \""))),
        });
    });
    // Changing only the base command can make overrides install both sets of dependencies.
    if manual {
        for finding in &mut findings {
            finding.replacement = None;
        }
    }
    findings
}

#[derive(Default)]
pub(super) struct GroupInstall<'a> {
    pub(super) groups: Vec<&'a str>,
    project: bool,
    only_binary: bool,
}

/// Restrict edits to complete, direct uv commands that use this checkout.
pub(super) fn install_groups(raw: &str) -> Option<GroupInstall<'_>> {
    let mut args = raw.split_ascii_whitespace();
    if !args.by_ref().take(3).eq(["uv", "pip", "install"]) {
        return None;
    }
    let mut install = GroupInstall::default();
    while let Some(arg) = args.next() {
        let (flag, value) = match arg.split_once('=') {
            Some(pair) => pair,
            None => (arg, args.next()?),
        };
        let value = super::unquote(value)?;
        match flag {
            "--group" if valid_name(value) => install.groups.push(value),
            "--project" if matches!(value, "{package}" | "{project}" | ".") => {
                install.project = true
            }
            "--only-binary" if valid_name(value) || value == ":all:" => install.only_binary = true,
            _ => return None,
        }
    }
    (!install.groups.is_empty()).then_some(install)
}

impl Project<'_> {
    pub(super) fn wheel_values(&self, field: &str, mut consume: impl FnMut(&Value)) {
        self.wheel_tables(|table| {
            if let Some(value) = table.get(field).and_then(Item::as_value) {
                if let Some(array) = value.as_array() {
                    // Earlier shell commands can change the working directory.
                    if matches!(field, "before-build" | "before-test") && array.len() > 1 {
                        return;
                    }
                    for item in array {
                        consume(item);
                    }
                } else {
                    consume(value);
                }
            }
        });
    }

    fn wheel_tables(&self, mut visit: impl FnMut(&dyn TableLike)) {
        let Some(wheel) = self.get(&["tool", "cibuildwheel"]) else {
            return;
        };
        if let Some(table) = wheel.as_table_like() {
            visit(table);
        }
        for platform in ["linux", "macos", "windows", "pyodide", "ios", "android"] {
            if let Some(table) = wheel.get(platform).and_then(Item::as_table_like) {
                visit(table);
            }
        }
        if let Some(overrides) = wheel.get("overrides") {
            for table in overrides.as_array_of_tables().into_iter().flatten() {
                visit(table);
            }
            for table in overrides
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_inline_table)
            {
                visit(table);
            }
        }
    }
}
