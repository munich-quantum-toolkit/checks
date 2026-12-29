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

use super::{STUBS, arguments, flags, option, sequence};
use crate::{
    config::Settings,
    diagnostic::{Source, Span, Violation},
    relative,
    rules::{Check, Fix, NoxFile, Rule},
};

use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    path::Path,
};

pub const SHADOWED: Rule = rule!(
    "BIND105",
    "shadowed-stub-pattern",
    Fix::Migration,
    Check::StubPatterns(shadowed),
);

pub const MISSING: Rule = rule!(
    "BIND107",
    "missing-stub-pattern-file",
    Fix::Migration,
    Check::PatternPaths(missing),
);

fn pattern_path(raw: &str) -> Option<String> {
    let path = relative(Path::new(raw)).ok()?;
    (path.starts_with("bindings/") && path.ends_with(".txt") && !path.ends_with("/CMakeLists.txt"))
        .then_some(path)
}

// A moved pattern can contain spaces. A second flag must stay a separate argument.
fn single_path(path: &str) -> bool {
    !path.split_whitespace().skip(1).any(|s| s.starts_with('-'))
}

pub(in crate::rules) fn single_argument(arg: &str) -> bool {
    option(arg, "-p", "--pattern-file").is_some_and(|s| single_path(s) && pattern_path(s).is_some())
}

fn configured<'a>(file: &'a NoxFile) -> &'a [(String, Range<usize>)] {
    file.patterns.get_or_init(|| {
        let mut paths = Vec::new();
        for call in file.calls(STUBS) {
            let Some(items) = arguments(call, file.source)
                .and_then(|a| sequence(a.stubgen?, file.source, "stubgen_args"))
            else {
                continue;
            };
            let mut next = false;
            for (node, arg) in flags(&items, file.source) {
                let Some(arg) = arg else {
                    next = false;
                    continue;
                };
                let name = if next {
                    Some(arg)
                } else {
                    option(arg, "-p", "--pattern-file")
                };
                if let Some(raw) = name
                    && let Some(path) = pattern_path(raw)
                {
                    let end = node.end_byte() - 1;
                    paths.push((path, end - raw.len()..end));
                }
                next = matches!(arg, "-p" | "--pattern-file");
            }
        }
        paths
    })
}

fn missing(file: &NoxFile, paths: &BTreeSet<String>, settings: &Settings) -> Vec<Violation> {
    let references = configured(file);
    let mut findings = Vec::new();
    for (path, range) in references {
        if paths.contains(path) || !settings.allows(&MISSING, path) {
            continue;
        }
        let name = Path::new(path).file_name();
        let mut alternatives = paths.iter().filter(|p| Path::new(p).file_name() == name);
        let replacement = alternatives.next().filter(|p| {
            alternatives.next().is_none()
                && references
                    .iter()
                    .filter(|(other, _)| Path::new(other).file_name() == name)
                    .count()
                    == 1
                && !p.contains(['\\', '\'', '"'])
                && !p.contains(char::is_control)
                && single_path(p)
        });
        findings.push(Violation {
            primary: Span::new("noxfile.py", file.source, range.clone()),
            related: None,
            message: format!("Missing nanobind pattern file `{path}`"),
            help: "Check the pattern path against the files under `bindings/`".into(),
            replacement: replacement.cloned(),
        });
    }
    findings
}

fn shadowed(file: &NoxFile, path: &str, source: &str) -> Vec<Violation> {
    if !configured(file).iter().any(|(p, _)| p == path) {
        return vec![];
    }
    // nanobind reads unindented queries in order and stops at the first match.
    let mut headers = Vec::new();
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        // Python also treats bare carriage returns as line breaks.
        if line.strip_suffix("\r\n").unwrap_or(line).contains('\r') {
            return vec![];
        }
        let text = line.trim_end();
        if !text.is_empty() && !text.starts_with(char::is_whitespace) && !text.starts_with('#') {
            if !text.ends_with(':') {
                return vec![];
            }
            headers.push((offset, text));
        }
        offset += line.len();
    }
    let locations = Source::new(path, source);
    let mut first = BTreeMap::new();
    let mut findings = Vec::new();
    for (i, &(start, query)) in headers.iter().enumerate() {
        let earlier = *first.entry(query).or_insert(start);
        if earlier == start {
            continue;
        }
        let end = headers.get(i + 1).map_or(source.len(), |h| h.0);
        let editable = !source[start..end]
            .lines()
            .any(|line| line.trim_start().starts_with('#'));
        let range = if editable {
            start..end
        } else {
            start..start + query.len()
        };
        findings.push(Violation {
            primary: locations.span(range),
            related: Some(locations.span(earlier..earlier + query.len())),
            message: "An earlier identical nanobind pattern always wins".into(),
            help: "Keep the intended replacement in the first block".into(),
            replacement: editable.then(String::new),
        });
    }
    findings
}
