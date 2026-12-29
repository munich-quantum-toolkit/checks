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

use super::{Check, Fix, Project, Rule, package::PATH};
use crate::diagnostic::{Finding, Span};
use toml_edit::Item;

pub const NATIVE: Rule = rule!(
    "PKG114",
    "native-build-cache",
    Fix::Migration,
    Check::Project(check),
);

pub const DIRECTORY: Rule = rule!(
    "PKG117",
    "shared-native-build-directory",
    Fix::Migration,
    Check::Project(|project| directory(project).into_iter().collect()),
);

const INPUTS: [&str; 5] = [
    "pyproject.toml",
    "CMakeLists.txt",
    "cmake/**/*",
    "include/**/*",
    "src/**/*",
];

fn scikit_build<'a>(project: &'a Project) -> Option<&'a Item> {
    project
        .get(&["build-system", "build-backend"])
        .filter(|v| v.as_str() == Some("scikit_build_core.build"))
}

fn check(project: &Project) -> Vec<Finding> {
    let Some(backend) = scikit_build(project) else {
        return vec![];
    };
    if project
        .get(&["tool", "scikit-build", "cmake", "source-dir"])
        .is_some_and(|v| !matches!(v.as_str(), Some("." | "./")))
    {
        return vec![];
    }
    let source = project.doc.raw();
    let setting = project.get(&["tool", "uv", "cache-keys"]);
    let keys = setting.and_then(Item::as_array);
    let mut missing = INPUTS.to_vec();
    for file in keys
        .into_iter()
        .flatten()
        .filter_map(|key| key.as_inline_table()?.get("file")?.as_str())
    {
        let file = file.trim_start_matches("./");
        if matches!(file, "**" | "**/*") {
            return vec![];
        }
        missing.retain(|&name| name != file && name.strip_suffix("/*") != Some(file));
    }
    if missing.is_empty() {
        return vec![];
    }
    let (at, replacement) = keys
        .filter(|keys| keys.iter().all(|key| key.is_inline_table()))
        .and_then(|keys| {
            let entries = missing
                .iter()
                .map(|name| format!(r#"{{ file = "{name}" }}"#))
                .collect::<Vec<_>>();
            project.insert_items(keys, None, &entries)
        })
        .unzip();
    let range = at
        .or_else(|| setting.and_then(Item::span))
        .unwrap_or_else(|| backend.span().unwrap());
    vec![Finding {
        code: NATIVE.code,
        severity: Default::default(),
        primary: Span::new(PATH, source, range),
        related: None,
        message: format!("Native build cache keys omit {}", missing.join(", ")),
        help: "Add the missing file entries to `tool.uv.cache-keys` for local rebuilds".into(),
        replacement,
    }]
}

fn directory(project: &Project) -> Option<Finding> {
    const TAG: &str = "{wheel_tag}";
    const MODE: &str = "{build_type}";
    scikit_build(project)?;
    let setting = project.get(&["tool", "scikit-build", "build-dir"])?;
    let dir = setting.as_str().filter(|s| !s.is_empty())?;
    // Doubled opening braces are literal in Python format strings.
    let fields = dir.replace("{{", "");
    let missing: Vec<_> = [TAG, MODE]
        .into_iter()
        .filter(|key| !fields.contains(key))
        .collect();
    if missing.is_empty() {
        return None;
    }
    let source = project.doc.raw();
    let range = setting.span()?;
    let raw = &source[range.clone()];
    let mut parts: Vec<_> = dir.split('/').collect();
    let replacement = (super::unquote(raw) == Some(dir)
        && parts.iter().all(|&part| {
            matches!(part, TAG | MODE)
                || (!matches!(part, "" | "." | "..") && !part.contains(['{', '}', '\\', ':']))
        }))
    .then(|| {
        let at = parts.iter().position(|p| *p == MODE).unwrap_or(parts.len());
        parts.splice(at..at, missing.iter().copied());
        raw.replace(dir, &parts.join("/"))
    });
    Some(Finding {
        code: DIRECTORY.code,
        severity: Default::default(),
        primary: Span::new(PATH, source, range),
        related: None,
        message: format!(
            "Persistent scikit-build-core directory omits {}",
            missing.join(" and ")
        ),
        help: "Separate wheel tags and CMake build types in `build-dir`".into(),
        replacement,
    })
}
