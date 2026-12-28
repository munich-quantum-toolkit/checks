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

use super::{Check, Finding, Fix, Project, Rule, Source};
use crate::rules::package::{canonical, valid_name};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
use regex::Regex;
use std::sync::LazyLock;

pub const QUOTES: Rule = Rule {
    code: "DOC103",
    name: "unquoted-install-extra",
    default: false,
    fix: Fix::Safe,
    explanation: include_str!("../../../docs/rules/DOC103.md"),
    check: Check::Markdown(quotes),
};

pub const MISSING: Rule = Rule {
    code: "DOC104",
    name: "unknown-install-extra",
    default: false,
    fix: Fix::None,
    explanation: include_str!("../../../docs/rules/DOC104.md"),
    check: Check::ProjectDocs(missing),
};

struct Requirement<'a> {
    raw: &'a str,
    package: &'a str,
    extras: &'a str,
    quoted: bool,
}

fn command<'a>(line: &'a str, found: &mut Vec<Requirement<'a>>) {
    static INSTALL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:\$ )?(?:uv (?:add|pip install)|(?:python3? -m )?pip3? install)[ \t]+")
            .unwrap()
    });
    let line = line.trim_start();
    let Some(prefix) = INSTALL.find(line) else {
        return;
    };
    for raw in line[prefix.end()..].split_ascii_whitespace() {
        if let Some(req) = requirement(raw) {
            found.push(req);
        } else if !valid_name(raw) && !matches!(raw, "-e" | "--editable" | "-U" | "--upgrade" | ".")
        {
            // An unsupported option, quote or expansion can change how later words are parsed.
            break;
        }
    }
}

fn requirement(raw: &str) -> Option<Requirement<'_>> {
    let value = match raw.chars().next()? {
        q @ ('\'' | '"') => raw.strip_prefix(q)?.strip_suffix(q)?,
        _ => raw,
    };
    let (package, extras) = value.strip_suffix(']')?.split_once('[')?;
    ((package == "." || valid_name(package)) && extras.split(',').all(valid_name)).then_some(
        Requirement {
            raw,
            package,
            extras,
            quoted: value != raw,
        },
    )
}

fn examples(source: &str) -> Vec<Requirement<'_>> {
    let mut found = Vec::new();
    if !source.contains('[') || !(source.contains("install") || source.contains("uv add")) {
        return found;
    }
    let mut shell = false;
    for (event, range) in Parser::new(source).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(language))) => {
                shell = matches!(
                    language.as_ref(),
                    "console" | "shell" | "shell-session" | "sh" | "bash" | "zsh"
                );
            }
            Event::End(TagEnd::CodeBlock) => shell = false,
            Event::Text(_) if shell => {
                for line in source[range].lines() {
                    command(line, &mut found);
                }
            }
            Event::Code(_) => {
                let code = source[range].trim_matches('`');
                if !code.contains(['\n', '\r']) {
                    command(code, &mut found);
                }
            }
            _ => {}
        }
    }
    found
}

fn quotes(path: &str, source: &str) -> Vec<Finding> {
    if matches!(path, "CHANGELOG.md" | "UPGRADING.md") {
        return vec![];
    }
    let file = Source::new(path, source);
    examples(source)
        .into_iter()
        .filter(|r| !r.quoted)
        .map(|r| Finding {
            code: QUOTES.code,
            severity: Default::default(),
            primary: file.span(source.substr_range(r.raw).unwrap().into()),
            related: None,
            message: "Shells can expand brackets in an unquoted dependency".into(),
            help: "Quote the requirement to pass its extras literally".into(),
            replacement: Some(format!("\"{}\"", r.raw)),
        })
        .collect()
}

fn missing(path: &str, source: &str, project: &Project) -> Vec<Finding> {
    let mut findings = Vec::new();
    let requirements = examples(source);
    if requirements.is_empty() {
        return findings;
    }
    let Some(name) = project.get(&["project", "name"]).and_then(|v| v.as_str()) else {
        return findings;
    };
    if project
        .get(&["project", "dynamic"])
        .and_then(|v| v.as_array())
        .is_some_and(|a| {
            a.iter()
                .any(|v| v.as_str() == Some("optional-dependencies"))
        })
    {
        return findings;
    }
    let package = canonical(name);
    let known: Vec<_> = project
        .get(&["project", "optional-dependencies"])
        .and_then(|v| v.as_table_like())
        .into_iter()
        .flat_map(|t| t.iter().map(|(key, _)| canonical(key)))
        .collect();
    let file = Source::new(path, source);
    for req in requirements {
        if canonical(req.package) != package {
            continue;
        }
        for extra in req.extras.split(',') {
            if !known.contains(&canonical(extra)) {
                findings.push(Finding {
                    code: MISSING.code,
                    severity: Default::default(),
                    primary: file.span(source.substr_range(extra).unwrap().into()),
                    related: None,
                    message: format!("`{name}` does not declare the `{extra}` extra"),
                    help: "Check the installation command against `project.optional-dependencies`"
                        .into(),
                    replacement: None,
                });
            }
        }
    }
    findings
}
