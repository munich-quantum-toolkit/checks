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

use super::{Bindings, Dependencies, PATH, argument, binding, nodes};
use crate::{
    diagnostic::{Finding, Span},
    rules::{Analysis, Check, Fix, Rule, review::RENOVATE_CONFIGS},
};
use regex::Regex;
use std::{collections::BTreeMap, sync::LazyLock};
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
        run: |inputs| Ok(check(inputs, &ANNOTATION)),
    },
};

pub const REPOSITORY: Rule = Rule {
    code: "REN102",
    name: "cmake-repository-mismatch",
    explanation: include_str!("../../../docs/rules/REN102.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Configured {
        primary: &[PATH],
        configs: RENOVATE_CONFIGS,
        run: |inputs| Ok(check(inputs, &REPOSITORY)),
    },
};

fn check(inputs: &Analysis, rule: &Rule) -> Vec<Finding> {
    let Some(Dependencies {
        source,
        tree: Some(tree),
        links,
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
    if rule.code == REPOSITORY.code {
        return links.iter().map(|link| link.finding(source)).collect();
    }
    nodes(tree)
        .filter(|n| n.kind() == "line_comment")
        .filter_map(|comment| match annotation(source, comment)? {
            Annotation::Missed(finding) => Some(finding),
            Annotation::Matched(_) => None,
        })
        .collect()
}

enum Annotation<'a> {
    Matched(&'a str),
    Missed(Finding),
}

fn annotation<'a>(source: &'a str, comment: Node) -> Option<Annotation<'a>> {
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
            return Some(Annotation::Matched(repo));
        }
    }
    Some(Annotation::Missed(Finding {
        code: ANNOTATION.code,
        severity: Default::default(),
        primary: Span::new(PATH, source, start..end),
        related: None,
        message: format!("The MQT Renovate preset cannot read the pin for `{repo}`"),
        help: "Put the exact annotation immediately before the matching set() command".into(),
        replacement: matches.then_some(canonical),
    }))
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

pub(super) struct Link<'a> {
    annotated: &'a str,
    url: &'a str,
    repository: String,
}

impl Link<'_> {
    fn finding(&self, source: &str) -> Finding {
        let span = |text| Span::new(PATH, source, source.substr_range(text).unwrap().into());
        Finding {
            code: REPOSITORY.code,
            primary: span(self.annotated),
            related: Some(span(self.url)),
            severity: Default::default(),
            message: format!(
                "Renovate tracks `{}` but FetchContent uses `{}`",
                self.annotated, self.repository
            ),
            help: "Check for an intentional fork before aligning depName with the fetch URL".into(),
            replacement: Some(self.repository.clone()),
        }
    }
}

fn variable(value: &str) -> Option<&str> {
    value.strip_prefix("${")?.strip_suffix('}')
}

pub(super) fn links<'a>(
    source: &'a str,
    values: &Bindings,
    declarations: Vec<(Node, Vec<&'a str>)>,
) -> Vec<Link<'a>> {
    let mut links = BTreeMap::new();
    for (command, args) in declarations {
        if let Some((key, link)) = fetch(source, values, command, &args) {
            // A shared revision may deliberately track an upstream across forks.
            links
                .entry(key)
                .and_modify(|l| *l = None)
                .or_insert(Some(link));
        }
    }
    links
        .into_values()
        .flatten()
        .filter(|l| !l.repository.eq_ignore_ascii_case(l.annotated))
        .collect()
}

fn fetch<'a>(
    source: &'a str,
    values: &Bindings,
    command: Node,
    args: &[&'a str],
) -> Option<(&'a str, Link<'a>)> {
    if args.iter().filter(|arg| arg.contains("://")).count() > 1 {
        return None;
    }
    let option = |key| {
        let mut candidates = args.windows(2).filter(|p| p[0] == key);
        let value = candidates.next()?[1];
        candidates.next().is_none().then_some(value)
    };
    let (url, rev, usage) = if let Some(git) = option("GIT_REPOSITORY") {
        (git, variable(option("GIT_TAG")?)?, command)
    } else {
        let raw = option("URL")?;
        let (url, usage) = if let Some(key) = variable(raw) {
            let value = binding(values, key, command)?;
            (argument(source, value), value)
        } else {
            (raw, command)
        };
        static REVISION: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(concat!(
                r"/(?:archive/(?:refs/tags/)?|releases/download/)v?",
                r"\$\{([A-Za-z_][A-Za-z0-9_]*)\}(?:[./]|$)",
            ))
            .unwrap()
        });
        let rev = REVISION.captures(url)?.get(1)?.as_str();
        (url, rev, usage)
    };
    let path = url.strip_prefix("https://github.com/")?;
    let (owner, rest) = path.split_once('/')?;
    let owner = if let Some(key) = variable(owner) {
        argument(source, binding(values, key, usage)?)
    } else {
        owner
    };
    let name = rest.split('/').next()?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    let repository = format!("{owner}/{name}");
    static SLUG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]+/[A-Za-z0-9_.-]+$").unwrap());
    if !SLUG.is_match(&repository) {
        return None;
    }
    let set = binding(values, rev, usage)?.parent()?.parent()?;
    let comment = set.prev_named_sibling()?;
    let Annotation::Matched(annotated) = annotation(source, comment)? else {
        return None;
    };
    if !SLUG.is_match(annotated) {
        return None;
    }
    Some((
        rev,
        Link {
            annotated,
            url,
            repository,
        },
    ))
}
