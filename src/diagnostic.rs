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
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Warning,
    #[default]
    Error,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Span {
    pub path: String,
    /// Half-open UTF-8 byte offsets from the start of the file.
    pub bytes: Range<usize>,
    /// One-based line number.
    pub line: usize,
    /// One-based Unicode scalar column.
    pub column: usize,
}

impl Span {
    pub fn new(path: &str, source: &str, bytes: Range<usize>) -> Self {
        let before = &source[..bytes.start];
        Self {
            path: path.into(),
            bytes,
            line: 1 + before.bytes().filter(|b| *b == b'\n').count(),
            column: 1 + before.rsplit('\n').next().unwrap().chars().count(),
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Finding {
    pub code: &'static str,
    pub message: String,
    pub severity: Severity,
    pub primary: Span,
    pub related: Option<Span>,
    pub help: String,
    /// A migration replaces exactly the primary span.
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
    pub changed: Vec<String>,
}
