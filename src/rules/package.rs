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

use super::{Check, Fix, Rule, lint, numeric_version};
use crate::diagnostic::{Finding, Span};
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};
use toml_edit::{Document, Item, Key, TableLike, Value};

pub const MISSING: Rule = rule!(
    "PKG101",
    "unknown-package-group",
    Fix::None,
    Check::Project(|project| project.check(&MISSING)),
);

pub const SPELLING: Rule = rule!(
    "PKG102",
    "dependency-reference-spelling",
    Fix::Safe,
    Check::Project(|project| project.check(&SPELLING)),
);

pub const INVALID: Rule = rule!(
    "PKG103",
    "invalid-group-name",
    Fix::None,
    Check::Project(|project| project.declarations(&INVALID)),
);

pub const DUPLICATE: Rule = rule!(
    "PKG104",
    "duplicate-dependency-group",
    Fix::None,
    Check::Project(|project| project.declarations(&DUPLICATE)),
);

pub const CYCLE: Rule = rule!(
    "PKG105",
    "cyclic-group-include",
    Fix::None,
    Check::Project(|project| project.cycles()),
);

pub const EXTRA: Rule = rule!(
    "PKG106",
    "unknown-package-extra",
    Fix::None,
    Check::Project(|project| project.extra_references(&EXTRA)),
);

pub const CLASSIFIER: Rule = rule!(
    "PKG107",
    "unsupported-python-classifier",
    Fix::Migration,
    Check::Project(|project| project.python_classifiers()),
);

pub const LICENSE: Rule = rule!(
    "PKG112",
    "license-classifier",
    Fix::Migration,
    Check::Project(|project| project.license_classifiers()),
);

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
            let Some((_, None)) = install_groups(command) else {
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

pub(super) const PATH: &str = "pyproject.toml";
pub(super) const UV_CONFIGS: &[&str] = &["uv.toml", PATH];

pub(super) const UV_MINIMUM: &str = env!("MQT_UV_MINIMUM");

pub const UV: Rule = rule!(
    "PKG110",
    "minimum-uv-version",
    Fix::Migration,
    Check::Tool {
        configs: UV_CONFIGS,
        run: |path, project| uv(path, project).into_iter().collect(),
    },
);

pub(super) fn meets_minimum(spec: &str, minimum: &str) -> bool {
    let floor = numeric_version(minimum).unwrap();
    spec.split(',').any(|part| {
        let part = part.trim();
        let bound = part
            .strip_prefix("==")
            .map(|v| v.trim().strip_suffix(".*").unwrap_or(v))
            .or_else(|| part.strip_prefix(">="))
            .or_else(|| part.strip_prefix("~="))
            .or_else(|| part.strip_prefix('>'));
        bound
            .and_then(|v| numeric_version(v.trim()))
            .is_some_and(|v| v >= floor)
    })
}

impl Project<'_> {
    pub(super) fn uv_requirement(&self, path: &str) -> Option<&Item> {
        self.tool_config(path, "uv")?.get("required-version")
    }
}

fn uv(path: &str, project: &Project) -> Option<Finding> {
    let source = project.doc.raw();
    let setting = format!("required-version = \">={UV_MINIMUM}\"");
    let (range, replacement) = if let Some(value) = project.uv_requirement(path) {
        let range = value.span()?;
        let spec = value.as_str().unwrap_or_default();
        if meets_minimum(spec, UV_MINIMUM) {
            return None;
        }
        let replacement = spec
            .trim()
            .strip_prefix(">=")
            .map(str::trim)
            .filter(|v| {
                numeric_version(v).is_some() && super::unquote(&source[range.clone()]) == Some(spec)
            })
            .map(|v| source[range.clone()].replace(v, UV_MINIMUM));
        (range, replacement)
    } else {
        lint::missing(path, project, "uv", None, &setting)?
    };
    Some(Finding {
        code: UV.code,
        severity: Default::default(),
        message: format!("Require uv {UV_MINIMUM} or newer"),
        primary: Span::new(path, source, range),
        related: None,
        help: format!("Set `{setting}` or a higher minimum"),
        replacement,
    })
}

pub(super) fn python_minor(version: &str) -> Option<u32> {
    let text = version.strip_prefix("3.")?;
    let minor = text.parse::<u32>().ok()?;
    (minor.to_string() == text).then_some(minor)
}

pub(super) fn valid_name(name: &str) -> bool {
    static VALID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?$").unwrap());
    VALID.is_match(name)
}

pub(super) fn module_name(name: &str) -> bool {
    static PART: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[_\p{XID_Start}]\p{XID_Continue}*$").unwrap());
    name.split('.').all(|part| PART.is_match(part))
}

pub(super) fn canonical(name: &str) -> String {
    static SEPARATORS: LazyLock<Regex> = LazyLock::new(|| Regex::new("[-_.]+").unwrap());
    SEPARATORS.replace_all(name, "-").to_ascii_lowercase()
}

pub(super) fn distribution(requirement: &str) -> &str {
    requirement
        .trim_start()
        .split(|c: char| !c.is_ascii_alphanumeric() && !"-_.".contains(c))
        .next()
        .unwrap()
}

pub(super) fn requires(value: &Value, package: &str) -> bool {
    value
        .as_str()
        .is_some_and(|s| canonical(distribution(s)) == package)
}

pub(super) fn specifier<'a>(requirement: &'a str, package: &str) -> Option<&'a str> {
    let text = requirement.trim();
    let name = distribution(text);
    (canonical(name) == package).then(|| text[name.len()..].trim_start())
}

/// A single, unconditional requirement bounded to one major.minor line.
pub(super) struct Pin<'a> {
    pub line: &'a str,
    pub spec: &'a str,
    pub range: std::ops::Range<usize>,
}

pub(super) fn release_line(spec: &str) -> Option<&str> {
    static SPEC: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(~=|==)\s*((?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*))\.([0-9]+|\*)$").unwrap()
    });
    let caps = SPEC.captures(spec)?;
    if &caps[1] == "~=" && &caps[3] == "*" {
        return None;
    }
    Some(caps.get(2)?.as_str())
}

pub(super) fn pin<'a>(values: &'a toml_edit::Array, package: &str) -> Option<Pin<'a>> {
    let mut entries = values
        .iter()
        .filter_map(|value| Some((value, specifier(value.as_str()?, package)?)));
    let (value, spec) = entries.next()?;
    if entries.next().is_some() {
        return None;
    }
    Some(Pin {
        line: release_line(spec)?,
        spec,
        range: value.span()?,
    })
}

/// Restrict edits to complete, direct uv commands that use this checkout.
fn install_groups(raw: &str) -> Option<(Vec<&str>, Option<&str>)> {
    let mut args = raw.split_ascii_whitespace();
    if !args.by_ref().take(3).eq(["uv", "pip", "install"]) {
        return None;
    }
    let mut groups = Vec::new();
    let mut project = None;
    while let Some(arg) = args.next() {
        let (flag, value) = match arg.split_once('=') {
            Some(pair) => pair,
            None => (arg, args.next()?),
        };
        let value = super::unquote(value)?;
        match flag {
            "--group" if valid_name(value) => groups.push(value),
            "--project" if matches!(value, "{package}" | "{project}" | ".") => {
                project = Some(value)
            }
            "--only-binary" if valid_name(value) || value == ":all:" => (),
            _ => return None,
        }
    }
    (!groups.is_empty()).then_some((groups, project))
}

pub(super) type Names = BTreeMap<String, Vec<Key>>;

fn names(table: Option<&Item>) -> Names {
    let mut keys = Names::new();
    if let Some(table) = table.and_then(Item::as_table_like) {
        for (name, _) in table.iter() {
            keys.entry(canonical(name))
                .or_default()
                .extend(table.key(name).cloned());
        }
    }
    keys
}

pub(super) fn unique<'a>(declarations: &'a Names, name: &str) -> Option<&'a Key> {
    let [key] = declarations.get(&canonical(name))?.as_slice() else {
        return None;
    };
    Some(key)
}

pub struct Project<'a> {
    pub(super) doc: Document<&'a str>,
    pub(super) groups: Names,
    extras: Names,
}

impl<'a> Project<'a> {
    pub fn parse(source: &'a str) -> Result<Self, toml_edit::TomlError> {
        let doc = Document::parse(source)?;
        let groups = names(doc.get("dependency-groups"));
        let extras = names(
            doc.get("project")
                .and_then(|p| p.get("optional-dependencies")),
        );
        Ok(Self {
            doc,
            groups,
            extras,
        })
    }

    pub(super) fn get(&self, path: &[&str]) -> Option<&Item> {
        path.iter()
            .try_fold(self.doc.as_item(), |item, &part| item.get(part))
    }

    pub(super) fn tool_config(&self, path: &str, name: &str) -> Option<&Item> {
        if path == PATH {
            self.get(&["tool", name])
        } else {
            Some(self.doc.as_item())
        }
    }

    pub(super) fn python_minimum(&self) -> Option<(&str, std::ops::Range<usize>)> {
        let v = self.get(&["project", "requires-python"])?;
        Some((v.as_str()?.trim().strip_prefix(">=")?.trim(), v.span()?))
    }

    fn classifiers(&self) -> impl Iterator<Item = &Value> {
        self.get(&["project", "classifiers"])
            .and_then(Item::as_array)
            .into_iter()
            .flatten()
    }

    pub(super) fn array_line_edit(&self, item: &Value, can_remove: bool) -> (Span, Option<String>) {
        let source = self.doc.raw();
        let mut range = item.span().unwrap();
        let start = source[..range.start].rfind('\n').map_or(0, |p| p + 1);
        let mut replacement = None;
        if can_remove
            && self.literal(item).is_some()
            && source[start..range.start].trim().is_empty()
            && let Some((tail, _)) = source[range.end..].split_once('\n')
            && tail.trim() == ","
        {
            range = start..range.end + tail.len() + 1;
            replacement = Some(String::new());
        }
        (Span::new(PATH, source, range), replacement)
    }

    fn license_classifiers(&self) -> Vec<Finding> {
        let license = self.get(&["project", "license"]);
        let can_remove = license
            .and_then(Item::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        self.classifiers()
            .filter_map(|item| {
                let text = item.as_str()?;
                if !text.starts_with("License ::") {
                    return None;
                }
                let (primary, replacement) = self.array_line_edit(item, can_remove);
                Some(Finding {
                    code: LICENSE.code,
                    severity: Default::default(),
                    primary,
                    related: license
                        .and_then(Item::span)
                        .map(|range| Span::new(PATH, self.doc.raw(), range)),
                    message: format!("PEP 639 deprecates the `{text}` classifier"),
                    help:
                        "Declare the SPDX expression in `project.license` and remove the classifier"
                            .into(),
                    replacement,
                })
            })
            .collect()
    }

    fn python_classifiers(&self) -> Vec<Finding> {
        let Some((floor, requirement)) = self.python_minimum() else {
            return vec![];
        };
        let Some([3, minimum, ..]) = super::numeric_version(floor) else {
            return vec![];
        };
        let versions = || {
            self.classifiers().filter_map(|item| {
                let text = item
                    .as_str()?
                    .strip_prefix("Programming Language :: Python :: ")?;
                Some((python_minor(text)?, item))
            })
        };
        // Nox needs at least one version classifier to build its default matrix.
        let can_remove = versions().any(|(minor, _)| minor >= minimum);
        let source = self.doc.raw();
        let mut findings = Vec::new();
        for (minor, item) in versions().filter(|(minor, _)| *minor < minimum) {
            let (primary, replacement) = self.array_line_edit(item, can_remove);
            findings.push(Finding {
                code: CLASSIFIER.code,
                severity: Default::default(),
                primary,
                related: Some(Span::new(PATH, source, requirement.clone())),
                message: format!("Python 3.{minor} is below the required minimum of {floor}"),
                help: "Remove the outdated classifier or revise the Python requirement".into(),
                replacement,
            });
        }
        findings
    }

    pub(super) fn extras(&self) -> Option<(&str, &Names)> {
        let name = self.get(&["project", "name"])?.as_str()?;
        if self
            .get(&["project", "dynamic"])
            .and_then(|v| v.as_array())
            .is_some_and(|a| {
                a.iter()
                    .any(|v| v.as_str() == Some("optional-dependencies"))
            })
        {
            return None;
        }
        Some((name, &self.extras))
    }

    pub(super) fn has_group(&self, name: &str) -> bool {
        self.groups.contains_key(&canonical(name))
    }

    pub(super) fn group(&self, name: &str) -> Option<(&str, &toml_edit::Array)> {
        let name = unique(&self.groups, name)?.get();
        Some((name, self.get(&["dependency-groups", name])?.as_array()?))
    }

    pub(super) fn expanded_groups<'p>(
        &'p self,
        groups: impl IntoIterator<Item = &'p str>,
    ) -> Option<BTreeMap<&'p str, &'p toml_edit::Array>> {
        let mut pending: Vec<_> = groups.into_iter().collect();
        let mut expanded = BTreeMap::new();
        while let Some(name) = pending.pop() {
            let (name, dependencies) = self.group(name)?;
            if expanded.insert(name, dependencies).is_some() {
                continue;
            }
            for item in dependencies {
                if !item.is_str() {
                    pending.push(item.as_inline_table()?.get("include-group")?.as_str()?);
                }
            }
        }
        Some(expanded)
    }

    pub(super) fn add_requirement(
        &self,
        group: &toml_edit::Array,
        name: &str,
        literal: &str,
    ) -> Option<(std::ops::Range<usize>, String)> {
        if group.iter().any(|entry| !entry.is_str()) {
            return None;
        }
        let next = group
            .iter()
            .find(|item| canonical(distribution(item.as_str().unwrap())).as_str() > name);
        self.insert_items(group, next, &[literal.to_owned()])
    }

    pub(super) fn insert_items(
        &self,
        array: &toml_edit::Array,
        before: Option<&Value>,
        items: &[String],
    ) -> Option<(std::ops::Range<usize>, String)> {
        let source = self.doc.raw();
        let span = array.span()?;
        if source[span.clone()].contains('#') {
            return None;
        }
        let start = span.start + 1;
        let Some(first) = array.get(0) else {
            return Some((start..start, items.join(", ")));
        };
        let gap = &source[start..first.span()?.start];
        let sep = if gap.is_empty() {
            ", ".to_owned()
        } else {
            format!(",{gap}")
        };
        let literal = items.join(&sep);
        let (at, insertion) = if let Some(next) = before {
            (next.span()?.start, format!("{literal}{sep}"))
        } else {
            (array.iter().last()?.span()?.end, format!("{sep}{literal}"))
        };
        Some((at..at, insertion))
    }

    pub(super) fn group_table(&self) -> Option<Span> {
        let key = self.doc.as_table().key("dependency-groups")?;
        Some(Span::new(PATH, self.doc.raw(), key.span()?))
    }

    fn declarations(&self, rule: &Rule) -> Vec<Finding> {
        let mut findings = Vec::new();
        let span = |key: &Key| key.span().map(|r| Span::new(PATH, self.doc.raw(), r));
        for keys in self.groups.values() {
            for (i, key) in keys.iter().enumerate() {
                let name = key.get();
                let (message, help, related) = if rule.code == INVALID.code && !valid_name(name) {
                    (
                        format!("Invalid dependency group name {name:?}"),
                        "Use ASCII letters, digits and internal hyphens, underscores or periods",
                        None,
                    )
                } else if rule.code == DUPLICATE.code && i > 0 && valid_name(name) {
                    (
                        format!(
                            "`{name}` and `{}` name the same dependency group",
                            keys[0].get()
                        ),
                        "Combine the groups or give one a distinct name and update its references",
                        span(&keys[0]),
                    )
                } else {
                    continue;
                };
                let Some(primary) = span(key) else { continue };
                findings.push(Finding {
                    code: rule.code,
                    severity: Default::default(),
                    primary,
                    related,
                    message,
                    help: help.into(),
                    replacement: None,
                });
            }
        }
        findings
    }

    fn includes(&self, name: &str) -> impl Iterator<Item = &Value> {
        self.get(&["dependency-groups", name])
            .and_then(Item::as_array)
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.as_inline_table()?.get("include-group"))
    }

    fn cycles(&self) -> Vec<Finding> {
        let mut findings = Vec::new();
        let mut seen = BTreeSet::new();
        let mut active = BTreeSet::new();
        for keys in self.groups.values() {
            let [root] = keys.as_slice() else { continue };
            if !valid_name(root.get()) || !seen.insert(root.get()) {
                continue;
            }
            active.insert(root.get());
            // Only a reference back into the current path closes a cycle.
            let mut stack = vec![(root.get(), self.includes(root.get()))];
            while let Some((group, links)) = stack.last_mut() {
                let Some(link) = links.next() else {
                    active.remove(*group);
                    stack.pop();
                    continue;
                };
                let Some(key) = link.as_str().and_then(|name| unique(&self.groups, name)) else {
                    continue;
                };
                let name = key.get();
                if !valid_name(name) {
                    continue;
                }
                if seen.insert(name) {
                    active.insert(name);
                    stack.push((name, self.includes(name)));
                } else if active.contains(name)
                    && let Some(range) = link.span()
                {
                    let source = self.doc.raw();
                    findings.push(Finding {
                        code: CYCLE.code,
                        severity: Default::default(),
                        primary: Span::new(PATH, source, range),
                        related: key.span().map(|r| Span::new(PATH, source, r)),
                        message: format!(
                            "Including `{name}` from `{group}` creates a dependency group cycle"
                        ),
                        help: "Break the cycle by removing or redirecting one include-group entry"
                            .into(),
                        replacement: None,
                    });
                }
            }
        }
        findings
    }

    fn check(&self, rule: &Rule) -> Vec<Finding> {
        let mut findings = if rule.code == SPELLING.code {
            self.extra_references(rule)
        } else {
            Vec::new()
        };
        for key in self.groups.values().flatten() {
            for value in self.includes(key.get()) {
                self.reference(value, "include-group", rule, &mut findings);
            }
        }
        let Some(tool) = self.doc.get("tool") else {
            return findings;
        };
        if let Some(defaults) = tool
            .get("uv")
            .and_then(|uv| uv.get("default-groups"))
            .and_then(Item::as_array)
        {
            for group in defaults {
                self.reference(group, "default-groups", rule, &mut findings);
            }
        }
        for field in ["test-groups", "before-build", "before-test"] {
            self.wheel_values(field, |value| {
                self.reference(value, field, rule, &mut findings);
            });
        }
        findings
    }

    pub(super) fn wheel_values(&self, field: &str, mut consume: impl FnMut(&Value)) {
        let Some(wheel) = self.get(&["tool", "cibuildwheel"]) else {
            return;
        };
        let mut visit = |table: &dyn TableLike| {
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

    // Escapes and multiline strings do not have a one-to-one byte mapping.
    fn literal(&self, value: &Value) -> Option<&str> {
        let raw = value.as_str()?;
        let span = value.span()?;
        let text = self.doc.raw().get(span.start + 1..span.end - 1)?;
        (text == raw).then_some(text)
    }

    fn extra_references(&self, rule: &Rule) -> Vec<Finding> {
        let Some((name, known)) = self.extras() else {
            return vec![];
        };
        let package = canonical(name);
        let source = self.doc.raw();
        let mut findings = Vec::new();
        let mut visit = |extras: &str| {
            for extra in extras.split(',').map(str::trim) {
                if !valid_name(extra) {
                    continue;
                }
                let primary =
                    || Span::new(PATH, source, source.substr_range(extra).unwrap().into());
                if rule.code == SPELLING.code {
                    findings.extend(self.spelling(rule, known, extra, primary));
                } else if !known.contains_key(&canonical(extra)) {
                    findings.push(Finding {
                        code: rule.code,
                        severity: Default::default(),
                        primary: primary(),
                        related: None,
                        message: format!("`{name}` does not declare the `{extra}` extra"),
                        help: "Check the name against `project.optional-dependencies`".into(),
                        replacement: None,
                    });
                }
            }
        };
        self.wheel_values("test-extras", |value| {
            if let Some(raw) = self.literal(value) {
                visit(raw);
            }
        });
        let Some(table) = self
            .get(&["project", "optional-dependencies"])
            .and_then(Item::as_table_like)
        else {
            return findings;
        };
        let requirements = table
            .iter()
            .filter_map(|(_, deps)| deps.as_array())
            .flatten()
            .filter_map(|value| self.literal(value));
        for raw in requirements {
            if let Some(spec) = specifier(raw, &package)
                && let Some((extras, tail)) = spec.strip_prefix('[').and_then(|s| s.split_once(']'))
                && (tail.trim().is_empty() || tail.trim_start().starts_with(';'))
            {
                visit(extras);
            }
        }
        findings
    }

    fn reference(&self, value: &Value, field: &str, rule: &Rule, findings: &mut Vec<Finding>) {
        let Some(raw) = self.literal(value) else {
            return;
        };
        let source = self.doc.raw();
        let mut visit = |name: &str| {
            if !valid_name(name) {
                return;
            }
            let primary = || Span::new(PATH, source, source.substr_range(name).unwrap().into());
            if rule.code == SPELLING.code {
                findings.extend(self.spelling(rule, &self.groups, name, primary));
            } else if !self.has_group(name) {
                findings.push(Finding {
                    code: rule.code,
                    severity: Default::default(),
                    primary: primary(),
                    related: self.group_table(),
                    message: format!("`{field}` requests undeclared dependency group `{name}`"),
                    help: "Correct the reference or declare the group in [dependency-groups]"
                        .into(),
                    replacement: None,
                });
            }
        };
        match field {
            "test-groups" => raw.split_whitespace().for_each(visit),
            "before-build" | "before-test" => {
                if let Some((groups, _)) = install_groups(raw) {
                    groups.into_iter().for_each(visit);
                }
            }
            _ => visit(raw),
        }
    }

    pub(super) fn spelling(
        &self,
        rule: &Rule,
        declarations: &Names,
        name: &str,
        primary: impl FnOnce() -> Span,
    ) -> Option<Finding> {
        let key = unique(declarations, name)?;
        if key.get() == name {
            return None;
        }
        Some(Finding {
            code: rule.code,
            severity: Default::default(),
            primary: primary(),
            related: key
                .span()
                .map(|range| Span::new(PATH, self.doc.raw(), range)),
            message: format!(
                "Use `{}` to match the declared spelling of `{name}`",
                key.get()
            ),
            help: "Only case and separator spelling differ".into(),
            replacement: Some(key.get().into()),
        })
    }
}
