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

pub(super) mod install;
pub(super) mod minimum;

use super::{Check, Fix, Project, Rule};
use crate::diagnostic::{Finding, Source, Span};
use pulldown_cmark::{CodeBlockKind, Event, LinkType, Parser, Tag, TagEnd};
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

/// Markdown renders links and code inside an image description as plain alt text.
pub(super) fn outside_alt_text() -> impl FnMut(&(Event<'_>, Range<usize>)) -> bool {
    let mut depth = 0;
    move |(event, _)| {
        if matches!(event, Event::End(TagEnd::Image)) {
            depth -= 1;
        }
        let visible = depth == 0;
        if matches!(event, Event::Start(Tag::Image { .. })) {
            depth += 1;
        }
        visible
    }
}

pub const WAIVER: Rule = rule!(
    "DOC101",
    "rst-review-waiver",
    Fix::None,
    Check::RstPolicy(waiver),
);

fn waiver(project: &Project, example: &str) -> Vec<Finding> {
    let Some((range, _)) = project.waiver("PC170") else {
        return vec![];
    };
    vec![Finding {
        code: WAIVER.code,
        severity: Default::default(),
        primary: Span::new("pyproject.toml", project.doc.raw(), range),
        related: None,
        message: "PC170 is waived but the project has reStructuredText documentation".into(),
        help: format!("Review coverage for `{example}` before keeping or removing the waiver"),
        replacement: None,
    }]
}

pub const RULE: Rule = rule!(
    "DOC102",
    "arxiv-abstract",
    Fix::Migration,
    Check::Markdown(check),
);

fn check(path: &str, source: &str) -> Vec<Finding> {
    static URL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^https://arxiv\.org/(?:html|pdf)/((?:[0-9]{4}\.[0-9]{4,5}|[a-z-]+/[0-9]{7})(?:v[0-9]+)?)(?:\.pdf)?$"
        ).unwrap()
    });
    if !source.contains("arxiv.org/") {
        return Vec::new();
    }
    let file = Source::new(path, source);
    let mut findings = Vec::new();
    for (event, range) in Parser::new(source)
        .into_offset_iter()
        .filter(outside_alt_text())
    {
        let Event::Start(Tag::Link {
            link_type: LinkType::Inline,
            dest_url,
            ..
        }) = event
        else {
            continue;
        };
        let Some(id) = URL.captures(&dest_url) else {
            continue;
        };
        // Require an exact inline destination. Leave titles, escaping and download labels alone.
        let Some(label) = source[range.clone()].strip_suffix(&format!("]({dest_url})")) else {
            continue;
        };
        let lower = label.to_ascii_lowercase();
        if ["pdf", "html", "download", "arxiv.org/"]
            .iter()
            .any(|s| lower.contains(s))
        {
            continue;
        }
        let end = range.end - 1;
        findings.push(Finding {
            code: RULE.code,
            severity: Default::default(),
            help: "Review the destination and preserve intentional download links".into(),
            primary: file.span(end - dest_url.len()..end),
            related: None,
            message: "Use the arXiv abstract for this citation".into(),
            replacement: Some(format!("https://arxiv.org/abs/{}", &id[1])),
        });
    }
    findings
}

/// Yield literal shell lines from fenced blocks and single-line code spans.
pub(super) fn commands(source: &str) -> impl Iterator<Item = &str> {
    let mut shell = false;
    Parser::new(source)
        .into_offset_iter()
        .filter(outside_alt_text())
        .filter_map(move |(event, range)| {
            match event {
                Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(language))) => {
                    shell = matches!(
                        language.as_ref(),
                        "console" | "shell" | "shell-session" | "sh" | "bash" | "zsh"
                    );
                }
                Event::End(TagEnd::CodeBlock) => shell = false,
                Event::Text(_) if shell => return Some(&source[range]),
                Event::Code(_) => {
                    let code = source[range].trim_matches('`');
                    if !code.contains(['\n', '\r']) {
                        return Some(code);
                    }
                }
                _ => {}
            }
            None
        })
        .flat_map(str::lines)
}
