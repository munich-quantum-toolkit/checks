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

use super::{STUBS, arguments, literal};
use crate::{
    diagnostic::{Finding, Span},
    relative,
    rules::{Check, Fix, NoxFile, Rule},
};
use std::collections::BTreeMap;
use std::path::Path;

pub const SHADOWED: Rule = Rule {
    code: "BIND105",
    name: "shadowed-stub-pattern",
    explanation: include_str!("../../../docs/rules/BIND105.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::StubPatterns(shadowed),
};

fn configured(file: &NoxFile, path: &str) -> bool {
    file.calls(STUBS).any(|call| {
        let Some(args) = arguments(call, file.source).and_then(|a| a.stubgen) else {
            return false;
        };
        if !matches!(args.kind(), "list" | "tuple") {
            return false;
        }
        let mut next = false;
        for node in args
            .named_children(&mut args.walk())
            .filter(|n| n.kind() != "comment")
        {
            let Some(arg) = literal(node, file.source) else {
                next = false;
                continue;
            };
            let name = if next {
                Some(arg)
            } else {
                arg.strip_prefix("--pattern-file=").or_else(|| {
                    arg.strip_prefix("-p")
                        .map(|s| s.strip_prefix('=').unwrap_or(s))
                })
            };
            if name.is_some_and(|s| relative(Path::new(s)).as_deref().is_ok_and(|p| p == path)) {
                return true;
            }
            next = matches!(arg, "-p" | "--pattern-file");
        }
        false
    })
}

fn shadowed(file: &NoxFile, path: &str, source: &str) -> Vec<Finding> {
    if !configured(file, path) {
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
        findings.push(Finding {
            code: SHADOWED.code,
            primary: Span::new(path, source, range),
            related: Some(Span::new(path, source, earlier..earlier + query.len())),
            message: "An earlier identical nanobind pattern always wins".into(),
            help: "Keep the intended replacement in the first block".into(),
            severity: Default::default(),
            replacement: editable.then(String::new),
        });
    }
    findings
}
