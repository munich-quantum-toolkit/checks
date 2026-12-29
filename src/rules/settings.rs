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

use super::{Project, newline, package::PATH};
use crate::diagnostic::{Span, line_start};
use std::ops::Range;
use toml_edit::{Array, Item, Value};

impl Project<'_> {
    pub(super) fn tool_config(&self, name: &str) -> Option<&Item> {
        if self.source.path == PATH {
            self.get(&["tool", name])
        } else {
            Some(self.doc.as_item())
        }
    }

    // Escapes and multiline strings do not have a one-to-one byte mapping.
    pub(super) fn literal(&self, value: &Value) -> Option<&str> {
        let raw = value.as_str()?;
        let span = value.span()?;
        let text = self.source.text.get(span.start + 1..span.end - 1)?;
        (text == raw).then_some(text)
    }

    pub(super) fn insert_items(
        &self,
        array: &Array,
        before: Option<&Value>,
        items: &[String],
    ) -> Option<(Range<usize>, String)> {
        let source = self.source.text;
        let span = array.span()?;
        if source[span.clone()].contains('#') {
            return None;
        }
        let start = span.start + 1;
        let Some(first) = array.get(0) else {
            return Some((start..start, items.join(", ")));
        };
        let gap = &source[start..first.span()?.start];
        let sep = if gap.is_empty() {
            ", ".to_owned()
        } else {
            format!(",{gap}")
        };
        let literal = items.join(&sep);
        let (at, insertion) = if let Some(next) = before {
            (next.span()?.start, format!("{literal}{sep}"))
        } else {
            (array.iter().last()?.span()?.end, format!("{sep}{literal}"))
        };
        Some((at..at, insertion))
    }

    pub(super) fn array_line_edit(&self, item: &Value, can_remove: bool) -> (Span, Option<String>) {
        let source = self.source.text;
        let mut range = item.span().unwrap();
        let start = line_start(&source[..range.start]);
        let mut replacement = None;
        if can_remove
            && self.literal(item).is_some()
            && source[start..range.start].trim().is_empty()
            && let Some((tail, _)) = source[range.end..].split_once('\n')
            && tail.trim() == ","
        {
            range = start..range.end + tail.len() + 1;
            replacement = Some(String::new());
        }
        (self.source.span(range), replacement)
    }

    pub(super) fn insert_key(
        &self,
        table: &Item,
        siblings: Option<&Item>,
        name: &str,
        setting: &str,
    ) -> (Range<usize>, Option<String>) {
        let range = table.span().unwrap_or_default();
        if !table
            .as_table()
            .is_some_and(|t| !t.is_dotted() && !t.is_implicit())
        {
            return (range, None);
        }
        // Insert in name order without rearranging existing keys or their comments.
        let previous = siblings.and_then(|item| {
            let (_, value) = item
                .as_table()?
                .iter()
                .take_while(|(k, v)| *k < name && v.is_str())
                .last()?;
            value.span()
        });
        self.after_line(previous.map_or(range.start, |span| span.end), setting)
    }

    fn after_line(&self, start: usize, setting: &str) -> (Range<usize>, Option<String>) {
        let source = self.source.text;
        let at = start + source[start..].lines().next().unwrap_or_default().len();
        (at..at, Some(format!("{}{setting}", newline(source))))
    }

    pub(super) fn missing_setting(
        &self,
        tool: &str,
        section: Option<&str>,
        setting: &str,
    ) -> Option<(Range<usize>, Option<String>)> {
        let path = self.source.path;
        let root = self.tool_config(tool);
        if root.is_none() {
            self.header()?;
        }
        let source = self.source.text;
        let body = source.trim_start_matches('\u{feff}');
        let bom = source.len() - body.len();
        let nl = newline(source);
        let target = match section {
            Some(name) => root.and_then(|r| r.get(name)),
            None if path == PATH => root,
            None => {
                let leading = &body[..body.len() - body.trim_start().len()];
                let at = bom + line_start(leading);
                return Some((at..at, Some(format!("{setting}{nl}"))));
            }
        };
        if let Some(item) = target {
            let range = item.span()?;
            let Some(table) = item.as_table().filter(|t| !t.is_dotted()) else {
                return Some((range, None));
            };
            if !table.is_implicit() {
                return Some(self.after_line(range.start, setting));
            }
        }
        if let Some(item) = root.or_else(|| self.get(&["tool"]))
            && !item.is_table()
        {
            return Some((item.span()?, None));
        }
        let name = if path == PATH {
            section.map_or_else(|| format!("tool.{tool}"), |s| format!("tool.{tool}.{s}"))
        } else {
            section?.to_owned()
        };
        let start = self
            .next_table(tool, section, root)
            .map(|p| line_start(&source[..p]).max(bom));
        let config = format!("[{name}]{nl}{setting}");
        if tool == "ruff" && path != PATH {
            let tail = source.trim_end_matches([' ', '\t']);
            let at = start.unwrap_or(tail.len());
            let prefix = &source[bom..at];
            // Appends to an unterminated file put the blank separator before the new table.
            if tail.ends_with('\n')
                || prefix.trim().is_empty()
                || (start.is_some() && !prefix.ends_with(&format!("{nl}{nl}")))
            {
                return Some((at..at, Some(format!("{config}{nl}"))));
            }
        }
        let at = start.unwrap_or(source.len());
        // Tables before the project metadata keep their separator on the right.
        if start.is_some()
            && (at == bom
                || (tool != "ruff" && root.is_some())
                || self.header().is_some_and(|r| at <= r.start))
        {
            return Some((at..at, Some(format!("{config}{nl}{nl}"))));
        }
        let at = source[..at].trim_end().len();
        if at == bom {
            return Some((at..at, Some(format!("{config}{nl}"))));
        }
        // Append at the line boundary so removing the last setting cannot consume the insertion.
        let (at, text) = if source.ends_with('\n')
            && let Some(offset) = source[at..].find('\n')
        {
            (at + offset + 1, format!("{nl}{config}{nl}"))
        } else {
            let trailing = source[at..].lines().next().unwrap_or_default();
            (at + trailing.len(), format!("{nl}{nl}{config}"))
        };
        Some((at..at, Some(text)))
    }

    fn next_table(&self, tool: &str, section: Option<&str>, root: Option<&Item>) -> Option<usize> {
        let path = self.source.path;
        // Insert before the next sibling so partial migrations use the same order as a combined fix.
        let sibling = match (path, tool, section) {
            (_, "ruff", Some(_)) => root.and_then(|table| table.get("lint")),
            (PATH, _, _) => root,
            _ => self.doc.as_table().iter().next().map(|(_, i)| i),
        };
        if let Some(at) = sibling.and_then(first_header) {
            return Some(at);
        }
        let later: &[&str] = match (path, tool) {
            (PATH, "ruff") => &["ty", "uv"],
            (PATH, "ty") => &["uv"],
            _ => return None,
        };
        // Do not split this tool's tables if peers already occur out of order.
        let from = root.and_then(first_header).unwrap_or_default();
        later
            .iter()
            .filter_map(|tool| self.tool_config(tool))
            .filter_map(first_header)
            .find(|&at| at >= from)
    }

    pub(super) fn project_header(&self, tool: &str) -> Option<Span> {
        if self.tool_config(tool).is_some() {
            return None;
        }
        self.header().map(|r| self.source.span(r))
    }

    fn header(&self) -> Option<Range<usize>> {
        let table = self
            .get(&["project"])
            .or_else(|| self.get(&["dependency-groups"]))?;
        table.span()
    }
}

// A child header can precede its parent or supply an implicit parent.
fn first_header(item: &Item) -> Option<usize> {
    if item.is_array_of_tables() {
        return Some(item.span()?.start);
    }
    let table = item.as_table()?;
    table
        .iter()
        .filter_map(|(_, child)| first_header(child))
        .chain(table.span().filter(|_| !table.is_dotted()).map(|r| r.start))
        .min()
}
