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

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{cell::OnceCell, ops::Range};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Warning,
    #[default]
    Error,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct Span {
    pub path: String,
    /// Half-open UTF-8 byte offsets from the start of the file.
    pub bytes: Range<usize>,
    /// One-based line number.
    pub line: usize,
    /// One-based Unicode scalar column.
    pub column: usize,
}

fn advance((line, column): (usize, usize), text: &str) -> (usize, usize) {
    match text.rsplit_once('\n') {
        None => (line, column + text.chars().count()),
        Some((_, tail)) => (
            line + text.bytes().filter(|b| *b == b'\n').count(),
            1 + tail.chars().count(),
        ),
    }
}

/// Byte offset of the line containing the end of this prefix.
pub fn line_start(prefix: &str) -> usize {
    prefix.rfind('\n').map_or(0, |i| i + 1)
}

impl Span {
    pub fn new(path: &str, source: &str, bytes: Range<usize>) -> Self {
        let (line, column) = advance((1, 1), &source[..bytes.start]);
        Self {
            path: path.into(),
            bytes,
            line,
            column,
        }
    }
}

/// Index byte blocks so long lines also have bounded Unicode column lookups.
pub struct Source<'a> {
    pub path: &'a str,
    pub text: &'a str,
    positions: OnceCell<Vec<(usize, usize)>>,
}

impl<'a> Source<'a> {
    pub fn new(path: &'a str, text: &'a str) -> Self {
        Self {
            path,
            text,
            positions: OnceCell::new(),
        }
    }

    /// Locate a nonempty slice borrowed from this file.
    pub fn span_of(&self, text: &str) -> Span {
        let bytes = self
            .text
            .substr_range(text)
            .expect("expected a substring of this source");
        self.span(bytes.into())
    }

    pub fn span(&self, bytes: Range<usize>) -> Span {
        const BLOCK: usize = 1024;
        if bytes.start < BLOCK {
            return Span::new(self.path, self.text, bytes);
        }
        let start = |i| self.text.floor_char_boundary(i * BLOCK);
        let positions = self.positions.get_or_init(|| {
            let mut out = vec![(1, 1)];
            for i in 1..=self.text.len() / BLOCK {
                out.push(advance(out[i - 1], &self.text[start(i - 1)..start(i)]));
            }
            out
        });
        let i = bytes.start / BLOCK;
        let (line, column) = advance(positions[i], &self.text[start(i)..bytes.start]);
        Span {
            path: self.path.into(),
            bytes,
            line,
            column,
        }
    }
}

/// A rule describes the occurrence. The engine supplies its identity and configured severity.
pub struct Violation {
    pub message: String,
    pub primary: Span,
    pub related: Option<Span>,
    pub help: String,
    pub replacement: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Finding {
    pub code: &'static str,
    pub message: String,
    pub severity: Severity,
    pub primary: Span,
    pub related: Option<Span>,
    pub help: String,
    /// An edit replaces exactly the primary span.
    pub replacement: Option<String>,
}

#[derive(Serialize, JsonSchema)]
pub struct Report {
    pub schema_version: u32,
    pub version: &'static str,
    pub selected: Vec<&'static str>,
    pub inputs: Vec<String>,
    pub diagnostics: Vec<Finding>,
    pub skipped: Vec<String>,
    // Rechecks compare a located skip by its input, even when earlier edits move it.
    #[serde(skip)]
    pub(crate) skip_keys: std::collections::BTreeMap<usize, String>,
    pub changed: Vec<String>,
}

impl Report {
    pub(crate) fn skipped_inputs(&self) -> impl Iterator<Item = &str> {
        self.skipped
            .iter()
            .enumerate()
            .map(|(i, reason)| self.skip_keys.get(&i).unwrap_or(reason).as_str())
    }
}

#[test]
fn indexed_locations_match_unicode_scalars_across_blocks() {
    // Split a multibyte character and a CRLF pair at different block boundaries.
    let text = format!(
        "{}🔍{}\r\n{}",
        "a".repeat(1023),
        "π".repeat(510),
        "α🦀\n\rβ".repeat(256)
    );
    let source = Source::new("source", &text);
    let mut line = 1;
    let mut column = 1;
    for (i, ch) in text.char_indices().chain([(text.len(), '\0')]) {
        let span = source.span(i..i);
        if i < text.len() {
            let end = i + ch.len_utf8();
            assert_eq!(source.span_of(&text[i..end]).bytes, i..end);
        }
        assert_eq!((span.line, span.column), (line, column), "byte {i}");
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
}
