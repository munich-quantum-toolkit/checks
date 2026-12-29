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
    Analysis, Check, Fix, Rule, numeric_version,
    package::{UV_CONFIGS, UV_MINIMUM},
    version_triplet,
};
use crate::diagnostic::{Finding, Span};
use anyhow::Result;
use regex::{Captures, Regex};
use std::sync::LazyLock;

pub(super) const DOCKERFILE: &str = ".devcontainer/Dockerfile";

pub const UV: Rule = rule!(
    "PKG108",
    "devcontainer-uv-minimum",
    Fix::Migration,
    Check::Configured {
        primary: &[DOCKERFILE],
        configs: UV_CONFIGS,
        run: uv,
    },
);

/// A matching line in a heredoc or a continued command is not an instruction.
pub(super) fn instruction<'a>(source: &'a str, pattern: &Regex) -> Option<Captures<'a>> {
    if source.contains("<<")
        || source.lines().any(|line| {
            line.trim_start()
                .strip_prefix('#')
                .is_some_and(|s| s.trim_start().to_ascii_lowercase().starts_with("escape"))
        })
    {
        return None;
    }
    let captures = pattern.captures(source)?;
    let previous = source[..captures.get(0)?.start()]
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'));
    (!previous.is_some_and(|s| s.ends_with('\\'))).then_some(captures)
}

fn uv(inputs: &Analysis) -> Result<Vec<Finding>> {
    static COPY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?m-u)^[ \t]*(?i:COPY)[ \t]+--from=ghcr\.io/astral-sh/uv:([0-9.]+)",
            r"[ \t]+/uv(?:[ \t]+/uvx)?[ \t]+/(?:usr/(?:local/)?)?bin/[ \t]*\r?$",
        ))
        .unwrap()
    });
    let source = &inputs.files[DOCKERFILE];
    let stages = source
        .lines()
        .filter_map(|line| line.split_ascii_whitespace().next())
        .filter(|name| name.eq_ignore_ascii_case("FROM"));
    if source.matches("ghcr.io/astral-sh/uv:").count() != 1 || stages.count() != 1 {
        return Ok(vec![]);
    }
    let Some(pin) = instruction(source, &COPY).and_then(|c| c.get(1)) else {
        return Ok(vec![]);
    };
    let mut floor = numeric_version(UV_MINIMUM).unwrap();
    let mut related = None;
    if let Some(&path) = UV_CONFIGS.iter().find(|p| inputs.files.contains_key(**p))
        && let Some(item) = inputs.toml(path)?.uv_requirement(path)
    {
        let Some(v) = item
            .as_str()
            .and_then(|v| v.trim().strip_prefix(">="))
            .and_then(|v| numeric_version(v.trim()))
        else {
            return Ok(vec![]);
        };
        if v >= floor {
            floor = v;
            related = item.span().map(|r| Span::new(path, &inputs.files[path], r));
        }
    }
    let [major, minor, patch, 0] = floor else {
        return Ok(vec![]);
    };
    if version_triplet(pin.as_str()).is_none_or(|v| v >= (major, minor, patch)) {
        return Ok(vec![]);
    }
    let minimum = format!("{major}.{minor}.{patch}");
    Ok(vec![Finding {
        code: UV.code,
        severity: Default::default(),
        primary: Span::new(DOCKERFILE, source, pin.range()),
        related,
        message: format!(
            "The dev container installs uv {} below the required {}",
            pin.as_str(),
            minimum
        ),
        help: "Copy uv from a published image that meets the project minimum".into(),
        replacement: Some(minimum),
    }])
}
