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

use super::{Check, Fix, Markdown, Rule, Violation};
use crate::rules::{
    Analysis,
    package::{PATH, canonical, valid_name},
    selectors,
};
use anyhow::Result;
use regex::Regex;
use std::sync::LazyLock;

pub const QUOTES: Rule = rule!(
    "DOC103",
    "unquoted-install-extra",
    Fix::Safe,
    Check::Markdown(quotes),
);

pub const MISSING: Rule = rule!(
    "DOC104",
    "unknown-install-extra",
    Fix::None,
    Check::ProjectDocs {
        applies: |_| true,
        metadata: PATH,
        run: missing,
    },
);

pub const SELECTOR: Rule = rule!(
    "DOC109",
    "documented-dependency-selector",
    Fix::Migration,
    Check::ProjectDocs {
        applies: |_| true,
        metadata: PATH,
        run: |doc, inputs| {
            let mut findings = Vec::new();
            if selectors::candidate(doc.file.text) {
                for line in doc.commands() {
                    findings.extend(selectors::shell(doc.file, line, inputs)?);
                }
            }
            Ok(findings)
        },
    },
);

pub(super) struct Requirement<'a> {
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
    let value = crate::rules::unquote(raw)?;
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

impl<'a> Markdown<'a> {
    fn requirements(&self) -> &[Requirement<'a>] {
        self.requirements.get_or_init(|| {
            let source = self.file.text;
            let mut found = Vec::new();
            if source.contains('[') && (source.contains("install") || source.contains("uv add")) {
                for line in self.commands() {
                    command(line, &mut found);
                }
            }
            found
        })
    }
}

fn quotes(doc: &Markdown) -> Vec<Violation> {
    let file = doc.file;
    if matches!(file.path, "CHANGELOG.md" | "UPGRADING.md") {
        return vec![];
    }
    doc.requirements()
        .iter()
        .filter(|r| !r.quoted)
        .map(|r| Violation {
            primary: file.span_of(r.raw),
            related: None,
            message: "Shells can expand brackets in an unquoted dependency".into(),
            help: "Quote the requirement to pass its extras literally".into(),
            replacement: Some(format!("\"{}\"", r.raw)),
        })
        .collect()
}

fn missing(doc: &Markdown, inputs: &Analysis) -> Result<Vec<Violation>> {
    let mut findings = Vec::new();
    let requirements = doc.requirements();
    if requirements.is_empty() {
        return Ok(findings);
    }
    let Some((name, known)) = inputs.project()?.extras() else {
        return Ok(findings);
    };
    let package = canonical(name);
    let file = doc.file;
    for req in requirements {
        if canonical(req.package) != package {
            continue;
        }
        for extra in req.extras.split(',') {
            if !known.contains_key(&canonical(extra)) {
                findings.push(Violation {
                    primary: file.span_of(extra),
                    related: None,
                    message: format!("`{name}` does not declare the `{extra}` extra"),
                    help: "Check the installation command against `project.optional-dependencies`"
                        .into(),
                    replacement: None,
                });
            }
        }
    }
    Ok(findings)
}
