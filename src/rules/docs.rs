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
pub(super) mod readme;
pub(super) mod urls;

use super::{Check, Fix, Project, Rule, package};
use crate::diagnostic::{Source, Violation};
use pulldown_cmark::{CodeBlockKind, Event, LinkType, Parser, Tag, TagEnd};
use regex::Regex;
use std::{cell::OnceCell, ops::Range, sync::LazyLock};

pub struct Markdown<'a> {
    pub(super) file: &'a Source<'a>,
    commands: OnceCell<Vec<&'a str>>,
    requirements: OnceCell<Vec<install::Requirement<'a>>>,
}

impl<'a> Markdown<'a> {
    pub(crate) fn new(file: &'a Source<'a>) -> Self {
        Self {
            file,
            commands: OnceCell::new(),
            requirements: OnceCell::new(),
        }
    }

    pub(super) fn commands(&self) -> impl Iterator<Item = &'a str> {
        self.commands
            .get_or_init(|| commands(self.file.text).collect())
            .iter()
            .copied()
    }
}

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

fn events(source: &str) -> impl Iterator<Item = (Event<'_>, Range<usize>)> {
    Parser::new(source)
        .into_offset_iter()
        .filter(outside_alt_text())
}

fn inline_destination(source: &str, span: Range<usize>, url: &str) -> Option<Range<usize>> {
    let label = source[span.clone()].strip_suffix(')')?.strip_suffix(url)?;
    label
        .ends_with("](")
        .then(|| span.end - 1 - url.len()..span.end - 1)
}

pub const WAIVER: Rule = rule!(
    "DOC101",
    "rst-review-waiver",
    Fix::Migration,
    Check::MarkdownProject(|project| {
        project.missing_waiver("PC170", "Documentation uses MyST Markdown")
    }),
);

pub const RST: Rule = rule!(
    "DOC108",
    "restructuredtext-page",
    Fix::None,
    Check::Rst(|file| vec![Violation {
        primary: file.span(0..0),
        related: None,
        message: "Documentation page uses reStructuredText".into(),
        help: "Convert the page to MyST Markdown, rename it to `.md` and update its links".into(),
        replacement: None,
    }]),
);

pub const RULE: Rule = rule!(
    "DOC102",
    "arxiv-abstract",
    Fix::Safe,
    Check::Markdown(check),
);

fn check(doc: &Markdown) -> Vec<Violation> {
    let file = doc.file;
    let source = file.text;
    static URL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^https://arxiv\.org/(?:html|pdf)/((?:[0-9]{4}\.[0-9]{4,5}|[a-z-]+/[0-9]{7})(?:v[0-9]+)?)(?:\.pdf)?$"
        ).unwrap()
    });
    if !source.contains("arxiv.org/") {
        return Vec::new();
    }
    let mut findings = Vec::new();
    for (event, range) in events(source) {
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
        let Some(dest) = inline_destination(source, range.clone(), &dest_url) else {
            continue;
        };
        let lower = source[range.start..dest.start].to_ascii_lowercase();
        if ["pdf", "html", "download", "arxiv.org/"]
            .iter()
            .any(|s| lower.contains(s))
        {
            continue;
        }
        findings.push(Violation {
            help: "Review the destination and preserve intentional download links".into(),
            primary: file.span(dest),
            related: None,
            message: "Use the arXiv abstract for this citation".into(),
            replacement: Some(format!("https://arxiv.org/abs/{}", &id[1])),
        });
    }
    findings
}

pub const BADGE: Rule = rule!(
    "DOC106",
    "readthedocs-badge-project",
    Fix::Migration,
    Check::ProjectDocs {
        applies: |path| path == "README.md",
        metadata: package::PATH,
        run: |doc, inputs| Ok(badges(doc.file, inputs.project()?)),
    },
);

fn badge_project(url: &str, package: Option<&str>) -> Option<String> {
    let (host, path) = url
        .strip_prefix("https://")?
        .split_once(".readthedocs.io")?;
    if host.contains('.')
        || !package::valid_name(host)
        || !(path.is_empty() || path.starts_with('/'))
    {
        return None;
    }
    if let Some(sub) = path.strip_prefix("/projects/") {
        let slug = format!("{host}-{}", sub.split(['/', '?', '#']).next()?);
        return (Some(slug.as_str()) == package).then_some(slug);
    }
    Some(host.to_owned())
}

fn badges(file: &Source, project: &Project) -> Vec<Violation> {
    let source = file.text;
    const PREFIX: &str = "https://img.shields.io/readthedocs/";
    if !source.contains(PREFIX) {
        return Vec::new();
    }
    let package = project
        .get(&["project", "name"])
        .and_then(|v| v.as_str())
        .filter(|s| package::valid_name(s))
        .map(package::canonical);
    let mut findings = Vec::new();
    let mut linked = None;
    for (event, span) in events(source) {
        match event {
            Event::Start(Tag::Link { dest_url, .. }) => {
                linked = badge_project(&dest_url, package.as_deref());
            }
            Event::End(TagEnd::Link) => linked = None,
            Event::Start(Tag::Image { dest_url, .. }) => {
                let Some(expected) = &linked else {
                    continue;
                };
                let Some(badge) = dest_url
                    .strip_prefix(PREFIX)
                    .and_then(|s| s.split(['?', '/', '#', '.']).next())
                else {
                    continue;
                };
                if badge == expected || !package::valid_name(badge) {
                    continue;
                }
                let edit = inline_destination(source, span.clone(), &dest_url).map(|dest| {
                    let start = dest.start + PREFIX.len();
                    start..start + badge.len()
                });
                findings.push(Violation {
                    primary: file.span(edit.clone().unwrap_or(span)),
                    related: None,
                    message: format!(
                        "Read the Docs badge shows `{badge}` but links to `{expected}`"
                    ),
                    help: format!("Confirm the linked project and use the slug `{expected}`"),
                    replacement: edit.map(|_| expected.clone()),
                });
            }
            _ => {}
        }
    }
    findings
}

/// Yield literal shell lines from fenced blocks and single-line code spans.
fn commands(source: &str) -> impl Iterator<Item = &str> {
    let mut shell = false;
    events(source)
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
