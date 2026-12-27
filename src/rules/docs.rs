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

use super::{Check, Fix, Project, Rule};
use crate::diagnostic::{Finding, Severity, Span};
use pulldown_cmark::{Event, LinkType, Parser, Tag};
use regex::Regex;
use std::sync::LazyLock;

pub const WAIVER: Rule = Rule {
    code: "DOC101",
    name: "rst-review-waiver",
    explanation: include_str!("../../docs/rules/DOC101.md"),
    default: false,
    fix: Fix::None,
    check: Check::RstPolicy(waiver),
};

fn waiver(project: &Project, example: &str) -> Vec<Finding> {
    let Some(range) = project
        .doc
        .get("tool")
        .and_then(|t| t.get("repo-review"))
        .and_then(|r| r.get("ignore"))
        .and_then(|i| i.as_table_like())
        .and_then(|t| t.key("PC170"))
        .and_then(|k| k.span())
    else {
        return vec![];
    };
    vec![Finding {
        code: WAIVER.code,
        severity: Severity::Warning,
        primary: Span::new("pyproject.toml", project.doc.raw(), range),
        related: None,
        message: "PC170 is waived but the project has reStructuredText documentation".into(),
        help: format!("Review coverage for `{example}` before keeping or removing the waiver"),
        replacement: None,
    }]
}

pub const RULE: Rule = Rule {
    code: "DOC102",
    name: "arxiv-abstract",
    explanation: include_str!("../../docs/rules/DOC102.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Markdown(check),
};

fn check(path: &str, source: &str) -> Vec<Finding> {
    static URL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^https://arxiv\.org/(?:html|pdf)/((?:[0-9]{4}\.[0-9]{4,5}|[a-z-]+/[0-9]{7})(?:v[0-9]+)?)(?:\.pdf)?$"
        ).unwrap()
    });
    if !source.contains("arxiv.org/") {
        return Vec::new();
    }
    let mut findings = Vec::new();
    for (event, range) in Parser::new(source).into_offset_iter() {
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
            primary: Span::new(path, source, end - dest_url.len()..end),
            related: None,
            message: "Use the arXiv abstract for this citation".into(),
            replacement: Some(format!("https://arxiv.org/abs/{}", &id[1])),
        });
    }
    findings
}
