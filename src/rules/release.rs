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
use pulldown_cmark::RefDefs;
use regex::Regex;
use std::sync::LazyLock;

pub const TARGET: Rule = Rule {
    code: "REL101",
    name: "mismatched-pr-link",
    explanation: include_str!("../../docs/rules/REL101.md"),
    default: false,
    fix: Fix::None,
    check: Check::Release(targets),
};

static PR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\[#([1-9][0-9]*)\]:[ \t]+https://github\.com/([A-Za-z0-9-]+/[A-Za-z0-9_.-]+)/pull/([1-9][0-9]*)/?$").unwrap()
});

fn targets(path: &str, source: &str, defs: &RefDefs) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (_, def) in defs.iter() {
        let Some(parts) = PR.captures(&source[def.span.clone()]) else {
            continue;
        };
        if parts[1] == parts[3] {
            continue;
        }
        let number = parts.get(3).unwrap();
        let start = def.span.start + number.start();
        findings.push(Finding {
            code: TARGET.code,
            severity: Default::default(),
            primary: Span::new(path, source, start..start + number.len()),
            related: None,
            message: format!(
                "Reference [#{}] links to PR #{} in {}",
                &parts[1], &parts[3], &parts[2]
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

fn pull_requests(path: &str, source: &str, defs: &RefDefs) -> Vec<Finding> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?im)^<!--[ \t]*(?:PR|pull request) links(?: \(sorted by PR number in descending order\))?[ \t]*-->(?:[ \t]*\r?\n)+",
        )
        .unwrap()
    });
    sorted_section(
        path,
        source,
        defs,
        (&HEADER, &["[#"]),
        &PULL_REQUESTS,
        "Order PR link definitions by descending PR number",
        |line| {
            let parts = PR.captures(line)?;
            let project = parts.get(2)?.as_str();
            if parts[1] != parts[3] {
                return None;
            }
            Some((project, std::cmp::Reverse(parts[1].parse::<u64>().ok()?)))
        },
    )
}

fn contributors(path: &str, source: &str, defs: &RefDefs) -> Vec<Finding> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?im)^<!--[ \t]*contributors?(?: links)?[ \t]*-->(?:[ \t]*\r?\n)+").unwrap()
    });
    static USER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^\[(\*\*)?@([a-zA-Z0-9-]+)(\*\*)?\]:[ \t]+https://github\.com/([a-zA-Z0-9-]+)/?$",
        )
        .unwrap()
    });
    sorted_section(
        path,
        source,
        defs,
        (&HEADER, &["[**@", "[@"]),
        &CONTRIBUTORS,
        "Order contributor link definitions alphabetically by GitHub login",
        |line| {
            let parts = USER.captures(line)?;
            if parts.get(1).is_some() != parts.get(3).is_some()
                || !parts[2].eq_ignore_ascii_case(&parts[4])
            {
                return None;
            }
            Some((
                parts.get(1).map_or("", |m| m.as_str()),
                parts[2].to_ascii_lowercase(),
            ))
        },
    )
}

fn sorted_section<'a, K: Ord>(
    path: &str,
    source: &'a str,
    defs: &RefDefs,
    (header, prefixes): (&Regex, &[&str]),
    rule: &Rule,
    message: &str,
    key: impl Fn(&'a str) -> Option<(&'a str, K)>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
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
            primary: Span::new(path, source, start..start + replacement.len()),
            related: None,
            message: message.into(),
            help: "Keep release entries and their visible credits in their original order".into(),
            replacement: Some(replacement),
        });
    }
    findings
}
