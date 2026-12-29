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

use super::{Check, Finding, Fix, Project, Regex, Rule, Span, package, readme};
use crate::rules::{Analysis, lint, package::PATH};
use anyhow::Result;
use std::{collections::BTreeSet, sync::LazyLock};

pub const DOCUMENTATION: Rule = rule!(
    "PKG115",
    "missing-documentation-url",
    Fix::Migration,
    Check::Configured {
        primary: &[PATH],
        configs: &["README.md"],
        run: |inputs| check(inputs, &DOCUMENTATION, "Documentation"),
    },
);

pub const CHANGELOG: Rule = rule!(
    "PKG116",
    "missing-changelog-url",
    Fix::Migration,
    Check::Configured {
        primary: &[PATH],
        configs: &["CHANGELOG.md"],
        run: |inputs| check(inputs, &CHANGELOG, "Changelog"),
    },
);

/// PyPA's well-known project URL labels and aliases.
fn label(key: &str) -> Option<&'static str> {
    let mut name = key.to_lowercase();
    name.retain(|c| !c.is_ascii_punctuation() && !c.is_ascii_whitespace() && c != '\u{b}');
    match name.as_str() {
        "source" | "sourcecode" | "repository" | "github" => Some("Source"),
        "homepage" => Some("Homepage"),
        "changelog" | "changes" | "whatsnew" | "history" => Some("Changelog"),
        "documentation" | "docs" => Some("Documentation"),
        _ => None,
    }
}

pub(super) fn github<'a>(project: &'a Project) -> Option<&'a str> {
    static REPO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^https://github\.com/([a-zA-Z0-9-]+/[a-zA-Z0-9_.-]+?)(?:\.git)?/?$").unwrap()
    });
    let urls = project.get(&["project", "urls"])?.as_table_like()?;
    for key in ["Source", "Homepage"] {
        let mut matches = urls.iter().filter(|(k, _)| label(k) == Some(key));
        if let Some((_, url)) = matches.next() {
            if matches.any(|(_, other)| other.as_str() != url.as_str()) {
                return None;
            }
            let repo = REPO.captures(url.as_str()?)?.get(1)?.as_str();
            return (!matches!(repo.split_once('/')?.1, "." | "..")).then_some(repo);
        }
    }
    None
}

fn documentation(project: &Project, readme: &str) -> BTreeSet<String> {
    static PAGE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^https://([a-z0-9][a-z0-9-]*)\.readthedocs\.io",
            r"(?:/projects/([a-z0-9][a-z0-9-]*))?(?:/(?:stable|latest))?/?$"
        ))
        .unwrap()
    });
    let name = package::canonical(
        project
            .get(&["project", "name"])
            .and_then(|n| n.as_str())
            .unwrap_or_default(),
    );
    let repo = github(project)
        .and_then(|s| s.split_once('/'))
        .map(|(_, r)| r);
    let mut links = BTreeSet::new();
    readme::links(readme, |url, image, _| {
        if image {
            return;
        }
        let Some(link) = PAGE.captures(url) else {
            return;
        };
        let host = &link[1];
        let ours = if let Some(alias) = link.get(2) {
            name.strip_prefix(host)
                .and_then(|s| s.strip_prefix('-'))
                .is_some_and(|p| p == alias.as_str() || repo == Some(alias.as_str()))
        } else {
            host == name || repo == Some(host)
        };
        if ours {
            links.insert(url.to_owned());
        }
    });
    links
}

fn check(inputs: &Analysis, rule: &Rule, name: &str) -> Result<Vec<Finding>> {
    Ok(missing(inputs.project()?, inputs.files, rule, name)
        .into_iter()
        .collect())
}

fn missing(project: &Project, files: &crate::Sources, rule: &Rule, name: &str) -> Option<Finding> {
    let urls = project.get(&["project", "urls"])?;
    if urls
        .as_table_like()?
        .iter()
        .any(|(key, _)| label(key) == Some(name))
    {
        return None;
    }
    let url = if rule.code == DOCUMENTATION.code {
        let mut links = documentation(project, files.get("README.md")?);
        match links.len() {
            0 => return None,
            1 => links.pop_first(),
            _ => None,
        }
    } else {
        files.get("CHANGELOG.md")?;
        github(project).and_then(|r| readme::target(r, "CHANGELOG.md", false))
    };
    let source = project.doc.raw();
    let range = urls.span()?;
    let (range, replacement) = if let Some(link) = url
        && urls
            .as_table()
            .is_some_and(|t| !t.is_dotted() && !t.is_implicit())
    {
        lint::after_header(source, range, &format!("{name} = \"{link}\""))
    } else {
        (range, None)
    };
    Some(Finding {
        code: rule.code,
        severity: Default::default(),
        primary: Span::new(PATH, source, range),
        related: None,
        message: format!("Package metadata is missing the `{name}` URL"),
        help: format!("Add a `{name}` link under `[project.urls]` and confirm its destination"),
        replacement,
    })
}
