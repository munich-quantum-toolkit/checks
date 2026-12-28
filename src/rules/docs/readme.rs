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
    Check, Event, Finding, Fix, Project, Regex, Rule, Source, Tag, events, inline_destination,
    package,
};
use html5gum::{DefaultEmitter, Token, Tokenizer};
use std::{ops::Range, sync::LazyLock};

pub const RULE: Rule = rule!(
    "DOC107",
    "relative-package-readme-link",
    Fix::Migration,
    Check::ProjectDocs {
        applies: |path| path == "README.md",
        metadata: package::PATH,
        run: |path, source, inputs| Ok(check(path, source, inputs.project()?)),
    },
);

fn github<'a>(project: &'a Project) -> Option<&'a str> {
    static REPO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^https://github\.com/([a-zA-Z0-9-]+/[a-zA-Z0-9_.-]+?)(?:\.git)?/?$").unwrap()
    });
    let urls = project.get(&["project", "urls"])?.as_table_like()?;
    for key in ["Repository", "Source", "Homepage"] {
        if let Some((_, url)) = urls.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            let repo = REPO.captures(url.as_str()?)?.get(1)?.as_str();
            return (!matches!(repo.split_once('/')?.1, "." | "..")).then_some(repo);
        }
    }
    None
}

fn target(repo: &str, url: &str, image: bool) -> Option<String> {
    let url = url.strip_prefix("./").unwrap_or(url);
    let path = url.split(['?', '#']).next()?;
    if path
        .strip_suffix('/')
        .unwrap_or(path)
        .split('/')
        .any(|p| matches!(p, "" | "." | ".."))
        || !path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.~/+".contains(&c))
    {
        return None;
    }
    if image {
        Some(format!(
            "https://raw.githubusercontent.com/{repo}/main/{url}"
        ))
    } else {
        let kind = if path.ends_with('/') { "tree" } else { "blob" };
        Some(format!("https://github.com/{repo}/{kind}/main/{url}"))
    }
}

fn check(path: &str, source: &str, project: &Project) -> Vec<Finding> {
    let Some(readme) = project.get(&["project", "readme"]) else {
        return vec![];
    };
    let name = readme.as_str().or_else(|| readme.get("file")?.as_str());
    if !matches!(name, Some("README.md" | "./README.md"))
        || readme
            .get("content-type")
            .and_then(|v| v.as_str())
            .and_then(|s| s.split(';').next())
            .is_some_and(|s| !s.trim().eq_ignore_ascii_case("text/markdown"))
    {
        return vec![];
    }
    static ABSOLUTE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:[A-Za-z][A-Za-z0-9+.\-]*:|//|#|$)").unwrap());
    let file = Source::new(path, source);
    let repo = github(project);
    let mut findings = Vec::new();
    let mut report = |url: &str, image: bool, span: Range<usize>| {
        if ABSOLUTE.is_match(url.trim()) {
            return;
        }
        let replacement = repo
            .filter(|_| &source[span.clone()] == url)
            .and_then(|repo| target(repo, url, image));
        findings.push(Finding {
            code: RULE.code,
            severity: Default::default(),
            primary: file.span(span),
            related: None,
            message: format!("Relative link `{url}` resolves against PyPI"),
            help: "Use an absolute URL and confirm the repository branch and path".into(),
            replacement,
        });
    };
    for (event, span) in events(source) {
        let (url, image) = match event {
            Event::Start(Tag::Link { dest_url, .. }) => (dest_url, false),
            Event::Start(Tag::Image { dest_url, .. }) => (dest_url, true),
            Event::Start(Tag::HtmlBlock) | Event::InlineHtml(_) => {
                html_links(source, span, &mut report);
                continue;
            }
            _ => continue,
        };
        let dest = inline_destination(source, span.clone(), &url).unwrap_or(span);
        report(&url, image, dest);
    }
    findings
}

fn html_links(source: &str, span: Range<usize>, report: &mut impl FnMut(&str, bool, Range<usize>)) {
    let emitter = DefaultEmitter::<usize>::new_with_span();
    for token in Tokenizer::new_with_emitter(&source[span.clone()], emitter) {
        let Ok(Token::StartTag(tag)) = token else {
            continue;
        };
        let (key, image) = match tag.name.as_slice() {
            b"a" => ("href", false),
            b"img" => ("src", true),
            _ => continue,
        };
        let Some(attr) = tag.attributes.get(key.as_bytes()) else {
            continue;
        };
        let Ok(url) = str::from_utf8(&attr.value) else {
            continue;
        };
        let end = span.start + attr.span.end;
        let Some((_, raw)) = source
            .get(span.start + attr.span.start..end)
            .and_then(|text| text.split_once('='))
        else {
            continue;
        };
        let value = raw.trim_start().trim_start_matches(['\'', '"']);
        let start = end - value.len();
        let value = value.trim_end_matches(['\'', '"', '>', ' ', '\n', '\r', '\t']);
        report(url, image, start..start + value.len());
    }
}
