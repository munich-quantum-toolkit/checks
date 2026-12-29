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

use super::{Check, Fix, Rule, includes};
use crate::diagnostic::{Finding, Source};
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

pub const BLANKET: Rule = rule!(
    "CPP101",
    "unscoped-nolint",
    Fix::Safe,
    suppression(|file| {
        file.findings(
            BLANKET.code,
            &file.comments.blanket,
            "This suppression silences every clang-tidy check",
            "Name the specific checks or remove the suppression",
            |text| {
                let (directive, names) = text.split_once(':')?;
                Some(format!("{directive}({})", names.trim()))
            },
        )
    }),
);

pub const SPACING: Rule = rule!(
    "CPP102",
    "spaced-nolint",
    Fix::Safe,
    suppression(|file| {
        file.findings(
            SPACING.code,
            &file.comments.spacing,
            "Whitespace makes clang-tidy ignore this check list",
            "Attach the list directly to the suppression",
            |_| Some(String::new()),
        )
    }),
);

pub const DOC_COMMENT: Rule = rule!(
    "CPP103",
    "nolint-doc-comment",
    Fix::Safe,
    suppression(|file| {
        file.findings(
            DOC_COMMENT.code,
            &file.comments.doc,
            "A clang-tidy suppression uses a documentation comment",
            "Use an ordinary line comment for the suppression",
            |_| Some("//".into()),
        )
    }),
);

static COMMANDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?m)^[ \t]*(///) {0,3}(",
        r"\\(?:param|tparam|returns?|throws?|brief|name|details|note|pre|post|warning|file|see)",
        r"|@(?:returns|throw))(?:[ \t\r\n\[]|$)"
    ))
    .unwrap()
});

pub const COMMAND: Rule = rule!(
    "CPP107",
    "doxygen-command-spelling",
    Fix::Safe,
    Check::Cpp {
        applies: |_, source| source.contains("///") && COMMANDS.is_match(source),
        run: commands,
    },
);

// A command can open an example anywhere on the line, including after a parameter.
fn literal_end<'a>(text: &'a str, mut end: Option<&'a str>) -> Option<&'a str> {
    static MARKER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"</?pre\b|[@\\](?:f[\[\]{}$]|[a-z]+)").unwrap());

    if let Some(fence) = end.filter(|s| s.starts_with(['`', '~'])) {
        return (!text.starts_with(fence)).then_some(fence);
    }
    if end.is_none() && (text.starts_with("```") || text.starts_with("~~~")) {
        let rest = text.trim_start_matches(text.as_bytes()[0] as char);
        return Some(&text[..text.len() - rest.len()]);
    }
    for marker in MARKER.find_iter(text) {
        let token = marker.as_str().trim_start_matches(['@', '\\']);
        if end == Some(token) {
            end = None;
        } else if end.is_none() || end == Some("</pre") {
            end = match token {
                "code" => Some("endcode"),
                "verbatim" => Some("endverbatim"),
                "dot" => Some("enddot"),
                "msc" => Some("endmsc"),
                "startuml" => Some("enduml"),
                "htmlonly" => Some("endhtmlonly"),
                "latexonly" => Some("endlatexonly"),
                "xmlonly" => Some("endxmlonly"),
                "manonly" => Some("endmanonly"),
                "rtfonly" => Some("endrtfonly"),
                "docbookonly" => Some("enddocbookonly"),
                "<pre" => Some("</pre"),
                "f[" => Some("f]"),
                "f{" => Some("f}"),
                "f$" => Some("f$"),
                _ => end,
            };
        }
    }
    end
}

fn doc_line(line: &str) -> Option<&str> {
    line.trim_start()
        .strip_prefix("//")?
        .strip_prefix(['/', '!'])
}

fn command_ranges(file: &CppFile, pattern: &Regex) -> Vec<Range<usize>> {
    let source = file.source.text;
    let root = file.tree.root_node();
    let mut end = None;
    let mut ranges = Vec::new();
    for line in source.lines() {
        let Some(text) = doc_line(line) else {
            // Doxygen can consume later comments after an unterminated example.
            if end.is_some() {
                break;
            }
            continue;
        };
        let literal = end.is_some();
        end = literal_end(text.trim_start(), end);
        if !literal && let Some(captures) = pattern.captures(line) {
            let start = source.substr_range(&captures[1]).unwrap().start;
            let tag = source.substr_range(&captures[2]).unwrap();
            if let Some(node) = root.named_descendant_for_byte_range(start, tag.end)
                && node.kind() == "comment"
                && node.start_byte() == start
            {
                ranges.push(tag.into());
            }
        }
    }
    ranges
}

fn commands(file: &CppFile) -> Vec<Finding> {
    file.findings(
        COMMAND.code,
        &command_ranges(file, &COMMANDS),
        "This Doxygen command uses a different spelling",
        "Use the @ prefix, @return for results and @throws for exceptions",
        |tag| {
            Some(match &tag[1..] {
                "returns" => "@return".into(),
                "throw" => "@throws".into(),
                name => format!("@{name}"),
            })
        },
    )
}

pub const BRIEF: Rule = rule!(
    "CPP108",
    "redundant-doxygen-brief",
    Fix::Safe,
    Check::Cpp {
        applies: |_, source| source.contains("/// @brief "),
        run: implicit_briefs,
    },
);

fn single_sentence(text: &str) -> bool {
    !text
        .split(['.', '?', '!'])
        .skip(1)
        .any(|s| s.starts_with(char::is_whitespace))
}

fn implicit_briefs(file: &CppFile) -> Vec<Finding> {
    static PATTERN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[ \t]*(///) (@brief )[A-Za-z0-9]").unwrap());
    let source = file.source.text;
    let mut ranges = command_ranges(file, &PATTERN);
    ranges.retain(|range| {
        let mut lines = source[range.end..].lines();
        let summary = lines.next().unwrap();
        let previous = source[..range.start].lines().rev().nth(1);
        !splice(summary)
            && single_sentence(summary)
            && previous.and_then(doc_line).is_none()
            && lines.next().and_then(doc_line).is_none()
    });
    file.findings(
        BRIEF.code,
        &ranges,
        "An isolated /// line is already a Doxygen summary",
        "Remove the redundant @brief command",
        |_| Some(String::new()),
    )
}

pub const BLOCK: Rule = rule!(
    "CPP106",
    "block-doc-comment",
    Fix::Migration,
    Check::Cpp {
        applies: |_, source| blocks(source).next().is_some(),
        run: |file| blocks(file.source.text)
            .filter_map(|start| doc_block(file, start))
            .collect(),
    },
);

fn blocks(source: &str) -> impl Iterator<Item = usize> + '_ {
    source
        .match_indices("/*")
        .filter_map(|(i, _)| source[i + 2..].starts_with(['*', '!']).then_some(i))
}

fn doc_block(file: &CppFile, start: usize) -> Option<Finding> {
    let source = file.source.text;
    let node = file
        .tree
        .root_node()
        .named_descendant_for_byte_range(start, start + 3)?;
    if node.kind() != "comment" || node.start_byte() != start {
        return None;
    }
    let body = source[start + 3..node.end_byte()].strip_suffix("*/")?;
    if body.starts_with(['*', '<']) || body.trim().is_empty() || body.contains("NOLINT") {
        return None;
    }
    let (before, indent) = source[..start]
        .rsplit_once('\n')
        .unwrap_or(("", &source[..start]));
    let after = &source[node.end_byte()..];
    let (tail, next) = after.split_once('\n').unwrap_or((after, ""));
    // A row of slashes can continue earlier documentation.
    let previous = before
        .rsplit('\n')
        .map(str::trim)
        .find(|line| line.len() <= 3 || !line.bytes().all(|b| b == b'/'))
        .unwrap_or_default();
    // A line comment would consume a following token or the next physical line.
    if !indent.trim().is_empty()
        || !tail.trim().is_empty()
        || splice(previous)
        || body.lines().any(splice)
    {
        return None;
    }
    let next = next.split('\n').next()?.trim_start();
    // Adjacent /// lines can turn a trailing ///< brief into a detailed description.
    let separate = previous
        .split_once("///<")
        .is_some_and(|(code, _)| code.trim_end().ends_with(';'));
    let group = body.trim_start().starts_with("@name ") && next.trim_end() == "///@{";
    let neighbor = previous.ends_with("*/")
        || previous.contains("///") && !separate
        || previous.contains("//!")
        || previous.contains("NOLINT")
        || next.starts_with("//") && next.contains("NOLINT")
        || !group
            && ["///", "//!", "/**", "/*!"]
                .iter()
                .any(|marker| next.starts_with(marker));
    let mut span = node.byte_range();
    let mut replacement = if neighbor {
        None
    } else {
        doc_lines(
            body,
            indent,
            tail.ends_with('\r'),
            source[start..].starts_with("/*!"),
        )
    };
    if separate && let Some(lines) = &mut replacement {
        span.start -= indent.len();
        let newline = if before.ends_with('\r') { "\r\n" } else { "\n" };
        *lines = format!("{newline}{indent}{lines}");
    }
    Some(Finding {
        code: BLOCK.code,
        severity: Default::default(),
        primary: file.source.span(span),
        related: None,
        message: "Documentation uses a block comment".into(),
        help: "Use /// for standalone documentation and review the rendered summary".into(),
        replacement,
    })
}

pub(super) fn splice(line: &str) -> bool {
    let line = line.trim_end();
    line.ends_with('\\') || line.ends_with("??/")
}

fn doc_lines(body: &str, indent: &str, crlf: bool, qt: bool) -> Option<String> {
    if body.contains("@verbatim") || body.contains("\\verbatim") {
        return None;
    }
    let newline = if crlf || body.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let body = body.trim_end();
    let mut lines = body.lines();
    let wrapped =
        !lines.next()?.trim().is_empty() && lines.all(|line| !line.trim_start().starts_with('*'));
    let mut result = String::new();
    for (i, line) in body.lines().enumerate() {
        let text = if i == 0 {
            line.trim_end()
        } else if wrapped {
            let text = line.trim_end().strip_prefix(indent)?.strip_prefix("   ")?;
            if text
                .strip_prefix(' ')
                .unwrap_or(text)
                .starts_with(char::is_whitespace)
            {
                return None;
            }
            text
        } else {
            line.trim().strip_prefix('*')?
        };
        if result.is_empty() && text.is_empty() {
            continue;
        }
        if !result.is_empty() {
            result.push_str(newline);
            result.push_str(indent);
        }
        result.push_str("///");
        if !text.is_empty() {
            result.push(' ');
            result.push_str(text.strip_prefix(' ').unwrap_or(text));
        }
    }
    let text = result.strip_prefix("/// ")?;
    let brief = text.starts_with("@brief ") || text.starts_with("\\brief ");
    let single_summary = brief && single_sentence(text);
    if qt {
        // MQT leaves QT_AUTOBRIEF off, even when JAVADOC_AUTOBRIEF is on.
        if brief && !single_summary {
            return None;
        }
        if !brief && !text.starts_with("@details") && !text.starts_with("\\details") {
            return Some(format!("/// @details{newline}{indent}{result}"));
        }
    } else if !result.contains('\n') && !single_summary {
        // A single /// line would be a brief even with automatic summaries off.
        result.push_str(newline);
        result.push_str(indent);
        result.push_str("///");
    }
    Some(result)
}

fn banner_end(source: &str) -> usize {
    let mut rest = source.trim_start_matches('\u{feff}').trim_ascii_start();
    loop {
        rest = if rest.starts_with("//") {
            rest.split_once('\n').map_or("", |(_, tail)| tail)
        } else if let Some(block) = rest.strip_prefix("/*") {
            block.split_once("*/").map_or("", |(_, tail)| tail)
        } else {
            return source.len() - rest.len();
        }
        .trim_ascii_start();
    }
}

/// Comment and include checks need lexical context up to the last candidate.
fn parse_input(source: &str, rules: impl Iterator<Item = &'static Rule>) -> &str {
    let mut end = 0;
    let mut nolint = false;
    for rule in rules {
        if rule.code == BLOCK.code {
            if let Some(start) = blocks(source).last() {
                let Some((_, rest)) = source[start + 2..].split_once("*/") else {
                    return source;
                };
                end = end.max(source.len() - rest.len());
            }
        } else if [BLANKET.code, SPACING.code, DOC_COMMENT.code].contains(&rule.code) {
            nolint = true;
        } else if [includes::PARENT.code, includes::TEST.code].contains(&rule.code) {
            end = end.max(includes::preamble_end(source).unwrap_or(source.len()));
        } else {
            return source;
        }
    }
    if nolint && let Some(start) = candidates(source).last() {
        let Some((line, rest)) = source[start..].split_once('\n') else {
            return source;
        };
        // A later terminator may put the apparent directive inside a block comment.
        if splice(line) || rest.contains("*/") {
            return source;
        }
        end = end.max(source.len() - rest.len());
    }
    &source[..end]
}

pub struct CppFile<'a> {
    pub(super) source: Source<'a>,
    pub(super) tree: tree_sitter::Tree,
    comments: Suppressions,
}

impl<'a> CppFile<'a> {
    /// Look up the syntax around each literal candidate without walking the entire tree.
    pub(super) fn nodes_at(
        &self,
        marker: &'static str,
    ) -> impl Iterator<Item = tree_sitter::Node<'_>> {
        let root = self.tree.root_node();
        self.source
            .text
            .match_indices(marker)
            .filter_map(move |(at, _)| root.named_descendant_for_byte_range(at, at + marker.len()))
    }

    pub fn supports(path: &Path) -> bool {
        const SKIP: &[&str] = &[
            "vendor",
            "vendored",
            "third_party",
            "third-party",
            "external",
            "extern",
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

    pub(crate) fn parse(
        path: &'a str,
        source: &'a str,
        rules: impl Iterator<Item = &'static Rule>,
    ) -> Result<Option<Self>> {
        let banner = source[..banner_end(source)].to_ascii_lowercase();
        if banner.contains("@generated")
            || banner.contains("do not edit")
            || (banner.contains("generated by") && banner.contains("do not modify"))
        {
            return Ok(None);
        }
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&tree_sitter_cpp::LANGUAGE.into())?;
        let input = parse_input(source, rules);
        let mut tree = parser.parse(input, None).context("Failed to parse C++")?;
        let mut comments = Suppressions::default();
        let root = tree.root_node();
        let mut end = 0;
        for start in candidates(input) {
            if start >= end
                && let Some(node) = root.named_descendant_for_byte_range(start, start + 1)
                && node.kind() == "comment"
                // The parser can end a line comment early at a NUL byte.
                && !source[node.end_byte()..].starts_with('\0')
            {
                comments.comment(node.start_byte(), &source[node.byte_range()]);
                end = node.end_byte();
            }
        }
        // A block comment can split a macro token and make its braces close the namespace.
        let mut masked = None;
        if root.has_error() && input.contains("#define") {
            for (i, _) in input.match_indices("/*") {
                if let Some(node) = root.named_descendant_for_byte_range(i, i + 2)
                    && node.kind() == "comment"
                    && node.parent().is_some_and(|p| p.is_error())
                    && node
                        .prev_named_sibling()
                        .is_some_and(|p| p.kind() == "preproc_arg")
                    && !input[node.byte_range()].contains('\n')
                {
                    masked.get_or_insert_with(|| input.as_bytes().to_vec())[node.byte_range()]
                        .fill(b' ');
                }
            }
        }
        if let Some(source) = masked {
            tree = parser.parse(source, None).context("Failed to parse C++")?;
        }
        Ok(Some(Self {
            source: Source::new(path, source),
            tree,
            comments,
        }))
    }

    fn findings(
        &self,
        code: &'static str,
        ranges: &[Range<usize>],
        message: &str,
        help: &str,
        replacement: fn(&str) -> Option<String>,
    ) -> Vec<Finding> {
        ranges
            .iter()
            .map(|bytes| Finding {
                code,
                severity: Default::default(),
                primary: self.source.span(bytes.clone()),
                related: None,
                message: message.into(),
                help: help.into(),
                replacement: replacement(&self.source.text[bytes.clone()]),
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
        let named = |list: &str| list.split(',').all(|c| CHECK.is_match(c.trim()));
        if &m[2] != "NOLINTBEGIN" && checks.is_some_and(named) {
            self.spacing.push(start + gap.start()..start + gap.end());
            return;
        }
        let mut end = keyword.end();
        if &m[2] != "NOLINTBEGIN"
            && let Some(suffix) = text[end..].strip_prefix(':')
        {
            let names = if &m[1] == "/*" {
                suffix.strip_suffix("*/").unwrap_or(suffix)
            } else {
                suffix
            }
            .trim_end();
            if named(names) {
                end += 1 + names.len();
            }
        }
        self.blanket.push(start + keyword.start()..start + end);
    }
}
