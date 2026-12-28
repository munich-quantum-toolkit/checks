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

use super::{Dependencies, PATH, nodes};
use crate::{
    diagnostic::{Finding, Span},
    rules::{Analysis, Check, Fix, Rule, review::RENOVATE_CONFIGS},
};
use regex::Regex;
use std::sync::LazyLock;
use tree_sitter::Node;

pub const ANNOTATION: Rule = Rule {
    code: "REN101",
    name: "unmatched-cmake-pin",
    explanation: include_str!("../../../docs/rules/REN101.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Configured {
        primary: &[PATH],
        configs: RENOVATE_CONFIGS,
        run: |inputs| Ok(check(inputs)),
    },
};

fn check(inputs: &Analysis) -> Vec<Finding> {
    let Some(Dependencies {
        source,
        tree: Some(tree),
        ..
    }) = &inputs.dependencies
    else {
        return vec![];
    };
    let Some(config) = RENOVATE_CONFIGS.iter().find_map(|p| inputs.files.get(*p)) else {
        return vec![];
    };
    static PRESET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r#"(?m)(?:^|[,{])\s*["']?extends["']?\s*:\s*\["#,
            r#"(?:\s*["'][^"'\n]*["']\s*,)*\s*"#,
            r#"["']github>munich-quantum-toolkit/templates//renovate/cmake["']"#,
        ))
        .unwrap()
    });
    if !PRESET.is_match(config) {
        return vec![];
    }
    nodes(tree)
        .filter(|n| n.kind() == "line_comment")
        .filter_map(|comment| annotation(source, comment))
        .collect()
}

fn annotation(source: &str, comment: Node) -> Option<Finding> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^#\s*renovate\s*:\s*datasource\s*=\s*(github-tags|github-releases)\s+depName\s*=\s*([^\s]+)$").unwrap()
    });
    let raw = source[comment.byte_range()].trim_end();
    let (_, [kind, repo]) = HEADER.captures(raw)?.extract();
    let start = comment.start_byte();
    let previous = source[..start].rsplit('\n').next()?;
    if !previous.trim().is_empty() {
        return None;
    }
    let canonical = format!("# renovate: datasource={kind} depName={repo}");
    let rest = &source[start + raw.len()..];
    let declaration = rest.trim_start_matches([' ', '\t', '\r', '\n']);
    let space = &rest[..rest.len() - declaration.len()];
    let matches = matches_set(kind, declaration);
    let mut end = start + raw.len();
    if matches {
        if let Some((before, _)) = space.rsplit_once('\n')
            && before.contains('\n')
        {
            end += before.trim_end_matches('\r').len();
        } else if raw == canonical {
            return None;
        }
    }
    Some(Finding {
        code: ANNOTATION.code,
        severity: Default::default(),
        primary: Span::new(PATH, source, start..end),
        related: None,
        message: format!("The MQT Renovate preset cannot read the pin for `{repo}`"),
        help: "Put the exact annotation immediately before the matching set() command".into(),
        replacement: matches.then_some(canonical),
    })
}

fn matches_set(kind: &str, declaration: &str) -> bool {
    // Match the two declaration forms in templates/renovate/cmake.json.
    static TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r#"^set\([A-Za-z_][A-Za-z0-9_]*\s+"[a-f0-9]{40}"[ \t]+"#,
            r"# tag=v?[0-9]+\.[0-9]+\.[0-9]+[ \t]*(?:\r?\n|$)"
        ))
        .unwrap()
    });
    static RELEASE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^set\([A-Za-z_][A-Za-z0-9_]*\s+"?v?[0-9]+\.[0-9]+\.[0-9]+"?[\s)]"#).unwrap()
    });
    let pattern = if kind == "github-tags" {
        &TAG
    } else {
        &RELEASE
    };
    pattern.is_match(declaration)
}
