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

use super::{Check, Fix, Rule};
use crate::diagnostic::{Finding, Span};
use pulldown_cmark::{BrokenLink, CowStr, Event, LinkType, OffsetIter, Options, Parser, Tag};
use regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;

type Resolver<'a> = fn(BrokenLink<'a>) -> Option<(CowStr<'a>, CowStr<'a>)>;

pub struct Release<'a> {
    path: &'a str,
    source: &'a str,
    parser: OffsetIter<'a, Resolver<'a>>,
    missing: Vec<Range<usize>>,
}

impl<'a> Release<'a> {
    pub fn parse(path: &'a str, source: &'a str) -> Self {
        // Surface unresolved shortcuts as link events, preserving literal examples and images.
        let resolve: Resolver = |link| {
            (link.link_type == LinkType::Shortcut
                && (link.reference.starts_with('#') || link.reference.contains('@')))
            .then_some(("".into(), "".into()))
        };
        let mut parser =
            Parser::new_with_broken_link_callback(source, Options::empty(), Some(resolve))
                .into_offset_iter();
        let missing = parser
            .by_ref()
            .filter_map(|(event, span)| {
                (matches!(
                    event,
                    Event::Start(Tag::Link {
                        link_type: LinkType::ShortcutUnknown,
                        ..
                    })
                ) && !source[span.end..].starts_with(':')
                    && !source[..span.start].ends_with('['))
                .then_some(span)
            })
            .collect();
        Self {
            path,
            source,
            parser,
            missing,
        }
    }
}

pub const TARGET: Rule = Rule {
    code: "REL101",
    name: "mismatched-pr-link",
    explanation: include_str!("../../docs/rules/REL101.md"),
    default: false,
    fix: Fix::None,
    check: Check::Release(targets),
};

static PR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^\[#(?<label>[1-9][0-9]*)\]:[ \t]+https://github\.com/",
        r"(?<project>[A-Za-z0-9-]+/[A-Za-z0-9_.-]*)/(?<path>pulls?)/(?<number>[1-9][0-9]*)/?$"
    ))
    .unwrap()
});

fn targets(file: &Release) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (_, def) in file.parser.reference_definitions().iter() {
        let Some(parts) = PR.captures(&file.source[def.span.clone()]) else {
            continue;
        };
        if parts["label"] == parts["number"] {
            continue;
        }
        let number = parts.name("number").unwrap();
        let start = def.span.start + number.start();
        findings.push(Finding {
            code: TARGET.code,
            severity: Default::default(),
            primary: Span::new(file.path, file.source, start..start + number.len()),
            related: None,
            message: format!(
                "Reference [#{}] links to PR #{} in {}",
                &parts["label"], &parts["number"], &parts["project"]
            ),
            help: "Check the PR against the release entry before correcting the label or URL"
                .into(),
            replacement: None,
        });
    }
    findings
}

pub const PULL_REQUESTS: Rule = Rule {
    code: "REL102",
    name: "pr-link-order",
    explanation: include_str!("../../docs/rules/REL102.md"),
    default: false,
    fix: Fix::Safe,
    check: Check::Release(pull_requests),
};

pub const CONTRIBUTORS: Rule = Rule {
    code: "REL103",
    name: "contributor-link-order",
    explanation: include_str!("../../docs/rules/REL103.md"),
    default: false,
    fix: Fix::Safe,
    check: Check::Release(contributors),
};

fn pull_requests(file: &Release) -> Vec<Finding> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?im)^<!--[ \t]*(?:PR|pull request) links(?: \(sorted by PR number in descending order\))?[ \t]*-->(?:[ \t]*\r?\n)+",
        )
        .unwrap()
    });
    sorted_section(
        file,
        (&HEADER, &["[#"]),
        &PULL_REQUESTS,
        "Order PR link definitions by descending PR number",
        |line| {
            let parts = PR.captures(line)?;
            let project = parts.name("project")?.as_str();
            if parts["label"] != parts["number"]
                || project.ends_with('/')
                || &parts["path"] != "pull"
            {
                return None;
            }
            Some((
                project,
                std::cmp::Reverse(parts["label"].parse::<u64>().ok()?),
            ))
        },
    )
}

fn contributors(file: &Release) -> Vec<Finding> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?im)^<!--[ \t]*contributors?(?: links)?[ \t]*-->(?:[ \t]*\r?\n)+").unwrap()
    });
    sorted_section(
        file,
        (&HEADER, &["[**@", "[@"]),
        &CONTRIBUTORS,
        "Order contributor link definitions alphabetically by GitHub login",
        |line| {
            let (style, login) = profile(line)?;
            Some((style, login.to_ascii_lowercase()))
        },
    )
}

fn sorted_section<'a, K: Ord>(
    file: &Release<'a>,
    (header, prefixes): (&Regex, &[&str]),
    rule: &Rule,
    message: &str,
    key: impl Fn(&'a str) -> Option<(&'a str, K)>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    let source = file.source;
    let defs = file.parser.reference_definitions();
    'section: for marker in header.find_iter(source) {
        let start = marker.end();
        let newline = if marker.as_str().ends_with("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut group = None;
        let mut rows = Vec::new();
        let mut offset = start;
        for line in source[start..]
            .lines()
            .take_while(|line| prefixes.iter().any(|prefix| line.starts_with(prefix)))
        {
            let Some((scope, sort_key)) = key(line) else {
                continue 'section;
            };
            // Only reorder complete, unique definitions. The parser excludes code,
            // examples, shadowed labels and definitions with a continuation.
            let label = line[1..].split_once("]:").unwrap().0;
            let span = offset..offset + line.len();
            if *group.get_or_insert(scope) != scope
                || !defs.get(label).is_some_and(|def| def.span == span)
            {
                continue 'section;
            }
            offset = span.end + newline.len();
            rows.push((sort_key, line));
        }
        if rows.is_sorted_by_key(|row| &row.0) {
            continue;
        }
        rows.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        // A single transposition in a long changelog should produce a small edit.
        let mut changed = rows
            .iter()
            .zip(source[start..].lines())
            .enumerate()
            .filter_map(|(i, ((_, row), old))| (*row != old).then_some(i));
        let first = changed.next().unwrap();
        let last = changed.last().unwrap_or(first);
        let start = start
            + rows[..first]
                .iter()
                .map(|(_, row)| row.len() + newline.len())
                .sum::<usize>();
        let replacement = rows[first..=last]
            .iter()
            .map(|(_, row)| *row)
            .collect::<Vec<_>>()
            .join(newline);
        findings.push(Finding {
            code: rule.code,
            severity: Default::default(),
            primary: Span::new(file.path, file.source, start..start + replacement.len()),
            related: None,
            message: message.into(),
            help: "Keep release entries and their visible credits in their original order".into(),
            replacement: Some(replacement),
        });
    }
    findings
}

fn profile(line: &str) -> Option<(&str, &str)> {
    static USER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^\[(\*\*)?@([a-zA-Z0-9-]+)(\*\*)?\]:[ \t]+https://github\.com/([a-zA-Z0-9-]+)/?$",
        )
        .unwrap()
    });
    let parts = USER.captures(line)?;
    if parts.get(1).is_some() != parts.get(3).is_some() || !parts[2].eq_ignore_ascii_case(&parts[4])
    {
        return None;
    }
    Some((
        parts.get(1).map_or("", |m| m.as_str()),
        parts.get(2)?.as_str(),
    ))
}

pub const MISSING_PR: Rule = Rule {
    code: "REL104",
    name: "missing-pr-reference",
    explanation: include_str!("../../docs/rules/REL104.md"),
    default: false,
    fix: Fix::None,
    check: Check::Release(|file| {
        static LABEL: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^\[#[1-9][0-9]*\]$").unwrap());
        file.missing
            .iter()
            .filter(|span| LABEL.is_match(&file.source[(*span).clone()]))
            .map(|span| Finding {
                code: MISSING_PR.code,
                severity: Default::default(),
                primary: Span::new(file.path, file.source, span.clone()),
                related: None,
                message: format!(
                    "Missing PR link definition for {}",
                    &file.source[span.clone()]
                ),
                help: "Check the number and add the matching PR definition to the release links"
                    .into(),
                replacement: None,
            })
            .collect()
    }),
};

pub const MISSING_USER: Rule = Rule {
    code: "REL105",
    name: "missing-contributor-reference",
    explanation: include_str!("../../docs/rules/REL105.md"),
    default: false,
    fix: Fix::Safe,
    check: Check::Release(|file| {
        file.missing
            .iter()
            .filter_map(|span| credit(file, span.clone()))
            .collect()
    }),
};

fn credit(file: &Release, span: Range<usize>) -> Option<Finding> {
    static LABEL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\[(?:\*\*)?@([A-Za-z0-9-]+)(?:\*\*)?\]$").unwrap());
    let label = &file.source[span.clone()];
    let login = LABEL.captures(label)?.get(1)?.as_str();
    let defs = file.parser.reference_definitions();
    let variants = [format!("**@{login}**"), format!("@{login}")];
    let mut candidates = variants.into_iter().filter_map(|variant| {
        let span = defs.get(&variant)?.span.clone();
        profile(&file.source[span.clone()])?;
        Some((
            format!("[{variant}]"),
            Span::new(file.path, file.source, span),
        ))
    });
    let (replacement, related) = candidates
        .next()
        .filter(|_| candidates.next().is_none())
        .unzip();
    Some(Finding {
        code: MISSING_USER.code,
        severity: Default::default(),
        primary: Span::new(file.path, file.source, span),
        related,
        message: format!("Unresolved contributor reference {label}"),
        help: "Check the login and match its contributor link definition".into(),
        replacement,
    })
}

pub const PR_PATH: Rule = Rule {
    code: "REL106",
    name: "invalid-pr-path",
    default: false,
    fix: Fix::Safe,
    explanation: include_str!("../../docs/rules/REL106.md"),
    check: Check::Release(|file| {
        file.parser
            .reference_definitions()
            .iter()
            .filter_map(|(_, def)| {
                let parts = PR.captures(&file.source[def.span.clone()])?;
                let missing = parts["project"].ends_with('/');
                if !missing && &parts["path"] == "pull" {
                    return None;
                }
                let segment = parts.name(if missing { "project" } else { "path" })?;
                let start = def.span.start + segment.start();
                Some(Finding {
                    code: PR_PATH.code,
                    severity: Default::default(),
                    primary: Span::new(file.path, file.source, start..start + segment.len()),
                    related: None,
                    message: if missing {
                        "GitHub PR link is missing the repository name"
                    } else {
                        "GitHub PR links use /pull/ before the number"
                    }
                    .into(),
                    help: "Use https://github.com/OWNER/REPOSITORY/pull/NUMBER".into(),
                    replacement: (!missing && parts["label"] == parts["number"])
                        .then(|| "pull".into()),
                })
            })
            .collect()
    }),
};
