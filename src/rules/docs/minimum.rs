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

use super::{Check, Finding, Fix, Rule, Severity, Source, Span};
use crate::rules::{CMAKE_ROOT, numeric_version, package};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

fn guide(path: &str) -> bool {
    matches!(
        path,
        "README.md"
            | "docs/installation.md"
            | "docs/dependencies.md"
            | "doc/installation.md"
            | "doc/dependencies.md"
    )
}

pub const CMAKE: Rule = Rule {
    code: "CMAKE104",
    name: "documented-cmake-minimum",
    explanation: include_str!("../../../docs/rules/CMAKE104.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::ProjectDocs {
        applies: guide,
        metadata: CMAKE_ROOT,
        run: |path, source, inputs| {
            let metadata = &inputs.files[CMAKE_ROOT];
            let minimum = inputs
                .cmake_minimum
                .and_then(|v| Some((v, metadata.substr_range(v)?.into())));
            Ok(check(path, source, &CMAKE, metadata, minimum))
        },
    },
};

pub const PYTHON: Rule = Rule {
    code: "DOC105",
    name: "documented-python-minimum",
    explanation: include_str!("../../../docs/rules/DOC105.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::ProjectDocs {
        applies: guide,
        metadata: package::PATH,
        run: |path, source, inputs| {
            let project = inputs.project()?;
            let minimum = project
                .doc
                .get("project")
                .and_then(|p| p.get("requires-python"))
                .and_then(|v| Some((v.as_str()?.trim().strip_prefix(">=")?.trim(), v.span()?)));
            Ok(check(path, source, &PYTHON, project.doc.raw(), minimum))
        },
    },
};

fn check(
    path: &str,
    source: &str,
    rule: &Rule,
    metadata: &str,
    floor: Option<(&str, Range<usize>)>,
) -> Vec<Finding> {
    static CLAIM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"\b(CMake|Python)\s+(?:(>=|≥)\s*)?([0-9]+\.[0-9]+(?:\.[0-9]+)?)",
            r"(\s+or\s+(?:later|newer|higher)\b)?"
        ))
        .unwrap()
    });
    static INTRO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)^[*_]*(?:CMake|Python|MQT|MQSC|install|use|building|to (?:build|install|run|use)",
            r"|(?:a )?(?:source|native) builds?|(?:this|the) (?:base )?(?:project|package|library))\b"
        )).unwrap()
    });
    let (tool, file) = if rule.code == CMAKE.code {
        ("CMake", CMAKE_ROOT)
    } else {
        ("Python", package::PATH)
    };
    if !source.contains(tool) {
        return vec![];
    }
    let Some((text, anchor)) = floor else {
        return vec![];
    };
    let Some(required) = numeric_version(text) else {
        return vec![];
    };
    let document = Source::new(path, source);
    let mut findings = Vec::new();
    let mut blocked = 0;
    let mut project = false;
    let mut prose = Parser::new(source)
        .into_offset_iter()
        .filter_map(|(event, range)| {
            match event {
                Event::Start(Tag::Paragraph) => project = INTRO.is_match(&source[range]),
                Event::End(TagEnd::Paragraph) => project = false,
                Event::Start(Tag::BlockQuote(_) | Tag::Link { .. } | Tag::Image { .. }) => {
                    blocked += 1
                }
                Event::End(TagEnd::BlockQuote(_) | TagEnd::Link | TagEnd::Image) => blocked -= 1,
                Event::Text(_) if project && blocked == 0 => return Some(range),
                _ => (),
            }
            None
        })
        .peekable();
    for claim in CLAIM.captures_iter(source) {
        if &claim[1] != tool
            || (claim.get(2).is_none() && claim.get(4).is_none())
            || !numeric_version(&claim[3]).is_some_and(|version| version < required)
        {
            continue;
        }
        let span = claim.get(3).unwrap().range();
        let rest = &source[span.end..];
        if claim.get(2).is_some()
            && (rest.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '-' | '+' | '_'))
                || rest
                    .strip_prefix('.')
                    .is_some_and(|s| s.starts_with(|c: char| c.is_ascii_digit() || c == '*'))
                || rest
                    .strip_prefix(',')
                    .is_some_and(|s| s.trim_start().starts_with(['<', '>', '=', '!', '~'])))
        {
            continue;
        }
        while prose.next_if(|item| item.end <= span.start).is_some() {}
        if !prose
            .peek()
            .is_some_and(|item| item.contains(&span.start) && span.end <= item.end)
        {
            continue;
        }
        findings.push(Finding {
            code: rule.code,
            severity: Severity::Warning,
            primary: document.span(span),
            related: Some(Span::new(file, metadata, anchor.clone())),
            message: format!(
                "Documented {tool} {} is below the project minimum {text}",
                &claim[3]
            ),
            help: format!(
                "Check the supported versions in `{file}` before updating this requirement"
            ),
            replacement: Some(text.to_owned()),
        });
    }
    findings
}
