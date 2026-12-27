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

use super::{Check, Fix, Rule, nodes};
use crate::diagnostic::{Finding, Span};
use anyhow::{Context, Result};
use regex::Regex;
use std::{ops::Range, path::Path, sync::LazyLock};

pub const BLANKET: Rule = Rule {
    code: "CPP101",
    name: "unscoped-nolint",
    explanation: include_str!("../../docs/rules/CPP101.md"),
    default: false,
    fix: Fix::None,
    check: Check::Cpp(|file| {
        file.findings(
            BLANKET.code,
            &file.blanket,
            "This suppression silences every clang-tidy check",
            "Name the specific checks or remove the suppression",
            None,
        )
    }),
};

pub const SPACING: Rule = Rule {
    code: "CPP102",
    name: "spaced-nolint",
    explanation: include_str!("../../docs/rules/CPP102.md"),
    default: false,
    fix: Fix::Safe,
    check: Check::Cpp(|file| {
        file.findings(
            SPACING.code,
            &file.spacing,
            "Whitespace makes clang-tidy ignore this check list",
            "Attach the list directly to the suppression",
            Some(""),
        )
    }),
};

pub const DOC_COMMENT: Rule = Rule {
    code: "CPP103",
    name: "nolint-doc-comment",
    explanation: include_str!("../../docs/rules/CPP103.md"),
    default: false,
    fix: Fix::Safe,
    check: Check::Cpp(|file| {
        file.findings(
            DOC_COMMENT.code,
            &file.doc,
            "A clang-tidy suppression uses a documentation comment",
            "Use an ordinary line comment for the suppression",
            Some("//"),
        )
    }),
};

pub struct CppFile<'a> {
    path: &'a str,
    source: &'a str,
    blanket: Vec<Range<usize>>,
    spacing: Vec<Range<usize>>,
    doc: Vec<Range<usize>>,
}

impl<'a> CppFile<'a> {
    pub fn supports(path: &Path) -> bool {
        const SKIP: &[&str] = &[
            "vendor",
            "vendored",
            "third_party",
            "third-party",
            "external",
            "_deps",
            "build",
            "generated",
            "node_modules",
        ];
        matches!(
            path.extension().and_then(|ext| ext.to_str()),
            Some("c" | "h" | "cc" | "hh" | "cpp" | "hpp" | "cxx" | "hxx" | "cu" | "cuh" | "inc")
        ) && !path
            .iter()
            .filter_map(|s| s.to_str())
            .any(|s| SKIP.contains(&s))
    }

    pub fn parse(path: &'a str, source: &'a str) -> Result<Self> {
        let mut file = Self {
            path,
            source,
            blanket: vec![],
            spacing: vec![],
            doc: vec![],
        };
        if !source.contains("NOLINT")
            || source.lines().take(12).any(|line| {
                line.contains("@generated") || line.to_ascii_uppercase().contains("DO NOT EDIT")
            })
        {
            return Ok(file);
        }
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&tree_sitter_cpp::LANGUAGE.into())?;
        let tree = parser.parse(source, None).context("Failed to parse C++")?;
        for node in nodes(&tree).filter(|node| node.kind() == "comment") {
            file.comment(node.start_byte(), &source[node.byte_range()]);
        }
        Ok(file)
    }

    fn comment(&mut self, start: usize, text: &str) {
        static DIRECTIVE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(concat!(
                r"^(///|//|/\*)[ \t]*(NOLINT(?:NEXTLINE|BEGIN|END)?)\b",
                r"([ \t]*)(?:\(([^()\r\n]*)\))?"
            ))
            .unwrap()
        });
        // Only repair built-in check families. A parenthesized reason can also contain a dash.
        static CHECK: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(concat!(
                r"^(?:abseil|altera|android|boost|bugprone|cert|clang-analyzer|clang-diagnostic|",
                r"concurrency|cppcoreguidelines|darwin|fuchsia|google|linuxkernel|llvm|llvmlibc|",
                r"misc|modernize|mpi|objc|openmp|performance|portability|readability|zircon)",
                r"-[a-zA-Z0-9_*][a-zA-Z0-9_.*-]*$"
            ))
            .unwrap()
        });
        if !text.contains("NOLINT") || text.trim_end().contains('\n') {
            return;
        }
        let Some(m) = DIRECTIVE.captures(text) else {
            return;
        };
        if &m[1] == "///" {
            self.doc.push(start..start + 3);
        }
        if &m[2] == "NOLINTEND" {
            return;
        }
        let keyword = m.get(2).unwrap();
        let gap = m.get(3).unwrap();
        let checks = m.get(4).map(|list| list.as_str());
        if gap.is_empty() && checks.is_some_and(|s| !s.split(',').any(|c| c.trim() == "*")) {
            return;
        }
        if &m[2] != "NOLINTBEGIN"
            && checks.is_some_and(|s| s.split(',').all(|c| CHECK.is_match(c.trim())))
        {
            self.spacing.push(start + gap.start()..start + gap.end());
        } else {
            self.blanket
                .push(start + keyword.start()..start + keyword.end());
        }
    }

    fn findings(
        &self,
        code: &'static str,
        ranges: &[Range<usize>],
        message: &str,
        help: &str,
        replacement: Option<&str>,
    ) -> Vec<Finding> {
        ranges
            .iter()
            .map(|bytes| Finding {
                code,
                severity: Default::default(),
                primary: Span::new(self.path, self.source, bytes.clone()),
                related: None,
                message: message.into(),
                help: help.into(),
                replacement: replacement.map(str::to_owned),
            })
            .collect()
    }
}
