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

use super::{Check, Fix, Rule, version_triplet};
use crate::diagnostic::{Finding, Source};
use pulldown_cmark::{BrokenLink, CowStr, Event, LinkType, OffsetIter, Options, Parser, Tag};
use regex::Regex;
use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::LazyLock;

type Resolver<'a> = fn(BrokenLink<'a>) -> Option<(CowStr<'a>, CowStr<'a>)>;

pub struct Release<'a> {
    source: Source<'a>,
    parser: OffsetIter<'a, Resolver<'a>>,
    credits: Vec<(Range<usize>, &'a str)>,
}

impl<'a> Release<'a> {
    pub fn parse(path: &'a str, source: &'a str) -> Self {
        // Surface unresolved shortcuts as link events, preserving literal examples and images.
        let resolve: Resolver = |link| {
            (link.link_type == LinkType::Shortcut && link.reference.contains('@'))
                .then_some(("".into(), "".into()))
        };
        let mut parser =
            Parser::new_with_broken_link_callback(source, Options::empty(), Some(resolve))
                .into_offset_iter();
        static LABEL: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^\[(?:\*\*)?@([A-Za-z0-9-]+)(?:\*\*)?\]$").unwrap());
        let credits = parser
            .by_ref()
            .filter(super::docs::outside_alt_text())
            .filter_map(|(event, span)| {
                let Event::Start(Tag::Link {
                    link_type: LinkType::Shortcut | LinkType::ShortcutUnknown,
                    ..
                }) = event
                else {
                    return None;
                };
                let label = &source[span.clone()];
                if !label.contains('@')
                    || label.starts_with("[**@") && label.ends_with("**]")
                    || source[span.end..].starts_with(':')
                    || source[..span.start].ends_with('[')
                {
                    return None;
                }
                Some((span, LABEL.captures(label)?.get(1)?.as_str()))
            })
            .collect();
        Self {
            source: Source::new(path, source),
            parser,
            credits,
        }
    }
}

pub const TARGET: Rule = rule!(
    "REL101",
    "mismatched-pr-link",
    Fix::None,
    Check::Release(targets),
);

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
        let Some(parts) = PR.captures(&file.source.text[def.span.clone()]) else {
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
            primary: file.source.span(start..start + number.len()),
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

pub const PULL_REQUESTS: Rule = rule!(
    "REL102",
    "pr-link-order",
    Fix::Safe,
    Check::Release(pull_requests),
);

pub const CONTRIBUTORS: Rule = rule!(
    "REL103",
    "contributor-link-order",
    Fix::Safe,
    Check::Release(contributors),
);

fn pull_requests(file: &Release) -> Vec<Finding> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?im)^<!--[ \t]*(?:PR|pull request) links(?: \(sorted by PR number in descending order\))?[ \t]*-->(?:[ \t]*\r?\n)+",
        )
        .unwrap()
    });
    sorted_section(
        file,
        (HEADER.find_iter(file.source.text).map(|m| m.end()), &["[#"]),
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
        Regex::new(r"(?i)^<!--\s*contributors?(?: links)?(?: \(sorted alphabetically\))?\s*-->$")
            .unwrap()
    });
    let mut starts = Vec::new();
    let mut findings = Vec::new();
    const TITLE: &str = "<!-- Contributor links (sorted alphabetically) -->";
    let text = file.source.text;
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    for (_, def) in file.parser.reference_definitions().iter() {
        if profile(&text[def.span.clone()]).is_none() {
            continue;
        }
        let before = &text[..def.span.start];
        if !before.is_empty() && !before.ends_with('\n') {
            continue;
        }
        let end = before.trim_end();
        let line = end.rsplit('\n').next().unwrap();
        let separated = before
            .lines()
            .next_back()
            .is_none_or(|s| s.trim().is_empty());
        if !separated && (line.starts_with("[**@") || line.starts_with("[@")) {
            continue;
        }
        if line.ends_with("-->") && !HEADER.is_match(line) {
            continue;
        }
        starts.push(def.span.start);
        if line == TITLE {
            continue;
        }
        let start = end.len() - line.len();
        let (range, replacement) = if line.ends_with("-->") {
            (start..end.len(), TITLE.to_owned())
        } else {
            let gap = if separated { "" } else { newline };
            (
                before.len()..before.len(),
                format!("{gap}{TITLE}{newline}{newline}"),
            )
        };
        findings.push(Finding {
            code: CONTRIBUTORS.code,
            severity: Default::default(),
            primary: file.source.span(range),
            related: None,
            message: "Mark contributor links as sorted alphabetically".into(),
            help: "State the sorting convention above the contributor definitions".into(),
            replacement: Some(replacement),
        });
    }
    findings.extend(sorted_section(
        file,
        (starts, &["[**@", "[@"]),
        &CONTRIBUTORS,
        "Order contributor link definitions alphabetically by GitHub login",
        |line| {
            // REL105 may be changing labels within this block in the same pass.
            let ("**", login) = profile(line)? else {
                return None;
            };
            Some(("", login.to_ascii_lowercase()))
        },
    ));
    findings
}

fn sorted_section<'a, K: Ord>(
    file: &Release<'a>,
    (starts, prefixes): (impl IntoIterator<Item = usize>, &[&str]),
    rule: &Rule,
    message: &str,
    key: impl Fn(&'a str) -> Option<(&'a str, K)>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    let source = file.source.text;
    let defs = file.parser.reference_definitions();
    'section: for start in starts {
        let newline =
            if source[..start].ends_with("\r\n") || (start == 0 && source.contains("\r\n")) {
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
            primary: file.source.span(start..start + replacement.len()),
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

pub const EMPHASIS: Rule = rule!(
    "REL105",
    "contributor-emphasis",
    Fix::Safe,
    Check::Release(emphasis),
);

fn emphasis(file: &Release) -> Vec<Finding> {
    let source = file.source.text;
    let defs = file.parser.reference_definitions();
    // Renaming a plain definition must leave no other use of its old label.
    // Include images, full references, examples and shadowed definitions.
    static PLAIN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[\s*(@[^\s\[\]]+)\s*\]").unwrap());
    let mut shared = BTreeSet::new();
    if source.contains("[@") {
        for label in PLAIN.captures_iter(source) {
            let at = label.get(0).unwrap().start();
            if let Some(def) = defs.get(&label[1])
                && at != def.span.start
                && file
                    .credits
                    .binary_search_by_key(&at, |(span, _)| span.start)
                    .is_err()
            {
                shared.insert(def.span.start);
            }
        }
    }
    let definitions = defs.iter().filter_map(|(id, def)| {
        if !id.starts_with('@') {
            return None;
        }
        let ("", login) = profile(&source[def.span.clone()])? else {
            return None;
        };
        Some((def.span.start..def.span.start + login.len() + 3, login))
    });
    let mut findings = Vec::new();
    for (span, login) in file.credits.iter().cloned().chain(definitions) {
        let user = format!("@{login}");
        let plain = defs.get(&user);
        let bold = format!("**@{login}**");
        if plain.is_some_and(|def| profile(&source[def.span.clone()]).is_none()) {
            continue;
        }
        let target = match (plain, defs.get(&bold)) {
            (Some(def), None) if !shared.contains(&def.span.start) => Some(def),
            (None, Some(def)) if profile(&source[def.span.clone()]).is_some() => Some(def),
            _ => None,
        };
        let related = target
            .filter(|def| def.span.start != span.start)
            .map(|def| file.source.span(def.span.clone()));
        findings.push(Finding {
            code: EMPHASIS.code,
            severity: Default::default(),
            primary: file.source.span(span),
            related,
            message: format!("Use bold emphasis for contributor `@{login}`"),
            help: format!("Use `[{bold}]` for the credit and its GitHub profile definition"),
            replacement: target.map(|_| format!("[{bold}]")),
        });
    }
    findings
}

pub const PR_PATH: Rule = rule!(
    "REL106",
    "invalid-pr-path",
    Fix::Safe,
    Check::Release(|file| {
        file.parser
            .reference_definitions()
            .iter()
            .filter_map(|(_, def)| {
                let parts = PR.captures(&file.source.text[def.span.clone()])?;
                let missing = parts["project"].ends_with('/');
                if !missing && &parts["path"] == "pull" {
                    return None;
                }
                let segment = parts.name(if missing { "project" } else { "path" })?;
                let start = def.span.start + segment.start();
                Some(Finding {
                    code: PR_PATH.code,
                    severity: Default::default(),
                    primary: file.source.span(start..start + segment.len()),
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
);

pub const SINGLE_TAG: Rule = rule!(
    "REL108",
    "single-tag-comparison",
    Fix::Migration,
    Check::Release(|file| {
        static SINGLE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(concat!(
                r"^\[[0-9.]+\]:[ \t]+https://github\.com/[A-Za-z0-9-]+/[A-Za-z0-9_.-]+/",
                r"(?<path>compare)/v?(?<tag>[0-9.]+)/?$"
            ))
            .unwrap()
        });
        file.parser
            .reference_definitions()
            .iter()
            .filter_map(|(label, def)| {
                version_triplet(label)?;
                let parts = SINGLE.captures(&file.source.text[def.span.clone()])?;
                if label != &parts["tag"] {
                    return None;
                }
                let path = parts.name("path")?;
                let start = def.span.start + path.start();
                Some(Finding {
                    code: SINGLE_TAG.code,
                    severity: Default::default(),
                    primary: file.source.span(start..start + path.len()),
                    related: None,
                    message: format!("Release [{label}] links to a comparison with a single tag"),
                    help: "Link to the release or compare two explicit tags".into(),
                    replacement: Some("releases/tag".into()),
                })
            })
            .collect()
    }),
);
