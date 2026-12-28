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
use anyhow::{Context, Result};
use regex::Regex;
use std::{ops::Range, path::Path, sync::LazyLock};

const fn suppression(run: fn(&CppFile) -> Vec<Finding>) -> Check {
    Check::Cpp {
        applies: |_, source| candidates(source).next().is_some(),
        run,
    }
}

// Ordinary comments with an adjacent, named list need no syntax tree.
fn candidates(source: &str) -> impl Iterator<Item = usize> + '_ {
    source
        .match_indices("NOLINT")
        .filter_map(|(start, keyword)| {
            let rest = source[start + keyword.len()..]
                .trim_start_matches(|c: char| c.is_ascii_uppercase());
            let delimiter = rest.strip_prefix('(').and_then(|list| {
                list.chars()
                    .find(|c| matches!(c, '(' | ')' | '*' | '\n' | '\r'))
            });
            if delimiter == Some(')') && !source[..start].trim_end().ends_with("///") {
                return None;
            }
            Some(start)
        })
}

pub const BLANKET: Rule = Rule {
    code: "CPP101",
    name: "unscoped-nolint",
    explanation: include_str!("../../docs/rules/CPP101.md"),
    default: false,
    fix: Fix::None,
    check: suppression(|file| {
        file.findings(
            BLANKET.code,
            &file.comments.blanket,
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
    check: suppression(|file| {
        file.findings(
            SPACING.code,
            &file.comments.spacing,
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
    check: suppression(|file| {
        file.findings(
            DOC_COMMENT.code,
            &file.comments.doc,
            "A clang-tidy suppression uses a documentation comment",
            "Use an ordinary line comment for the suppression",
            Some("//"),
        )
    }),
};

pub struct CppFile<'a> {
    pub(super) path: &'a str,
    pub(super) source: &'a str,
    pub(super) tree: tree_sitter::Tree,
    comments: Suppressions,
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

    pub(crate) fn generated(source: &str) -> bool {
        source.lines().take(12).any(|line| {
            line.contains("@generated") || line.to_ascii_uppercase().contains("DO NOT EDIT")
        })
    }

    pub fn parse(path: &'a str, source: &'a str) -> Result<Self> {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&tree_sitter_cpp::LANGUAGE.into())?;
        let tree = parser.parse(source, None).context("Failed to parse C++")?;
        let mut comments = Suppressions::default();
        let root = tree.root_node();
        let mut end = 0;
        for start in candidates(source) {
            if start >= end
                && let Some(node) = root.named_descendant_for_byte_range(start, start + 1)
                && node.kind() == "comment"
            {
                comments.comment(node.start_byte(), &source[node.byte_range()]);
                end = node.end_byte();
            }
        }
        Ok(Self {
            path,
            source,
            tree,
            comments,
        })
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

#[derive(Default)]
struct Suppressions {
    blanket: Vec<Range<usize>>,
    spacing: Vec<Range<usize>>,
    doc: Vec<Range<usize>>,
}

impl Suppressions {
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
        if text.trim_end().contains('\n') {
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
}
