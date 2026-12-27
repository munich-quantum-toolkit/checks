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

use crate::{
    Sources,
    config::Settings,
    diagnostic::{Finding, Report},
    rules::Check,
};
use anyhow::{Result, ensure};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

fn updated(source: &str, edits: &[&Finding]) -> Result<String> {
    let mut next = source.to_owned();
    let mut limit = source.len();
    let mut previous = None;
    for edit in edits.iter().rev() {
        let range = &edit.primary.bytes;
        let replacement = edit.replacement.as_deref().expect("only edits are grouped");
        if previous == Some((range, replacement)) {
            continue;
        }
        ensure!(
            !range.is_empty() && range.end <= limit && source.get(range.clone()).is_some(),
            "Invalid or conflicting edits in {}",
            edit.primary.path
        );
        limit = range.start;
        next.replace_range(range.clone(), replacement);
        previous = Some((range, replacement));
    }
    Ok(next)
}

/// Validate the entire batch before performing the first per-file replacement.
pub fn apply(
    report: &mut Report,
    files: &Sources,
    settings: &Settings,
    preview: bool,
    allowed: &[String],
) -> Result<String> {
    let mut groups = BTreeMap::new();
    for f in &report.diagnostics {
        if f.replacement.is_some() && (preview || allowed.iter().any(|s| s == f.code)) {
            groups
                .entry(&f.primary.path)
                .or_insert_with(Vec::new)
                .push(f);
        }
    }
    let mut changes = Vec::new();
    let mut patch = String::new();
    for (path, edits) in groups {
        let source = &files[path];
        let next = updated(source, &edits)?;
        for rule in &settings.rules {
            if let Check::Markdown(check) = rule.check
                && settings.allows(rule, path)
            {
                let after = check(path, &next);
                ensure!(
                    after.is_empty(),
                    "Recheck failed for {} in {path}",
                    rule.code
                );
            }
        }
        if preview {
            patch.push_str(
                &similar::TextDiff::from_lines(source, &next)
                    .unified_diff()
                    .header(&format!("a/{path}"), &format!("b/{path}"))
                    .to_string(),
            );
        } else {
            changes.push((path.clone(), next));
        }
    }
    for (path, next) in changes {
        let p = Path::new(&path);
        let mut temp = tempfile::NamedTempFile::new_in(p.parent().unwrap())?;
        temp.write_all(next.as_bytes())?;
        let meta = p.symlink_metadata()?;
        ensure!(
            meta.is_file()
                && !meta.permissions().readonly()
                && fs::read_to_string(p)? == files[&path],
            "Cannot safely update {path}"
        );
        temp.as_file().set_permissions(meta.permissions())?;
        temp.persist(p)?;
        report.changed.push(path);
    }
    report
        .diagnostics
        .retain(|f| !report.changed.contains(&f.primary.path));
    Ok(patch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::Span;

    #[test]
    fn only_identical_edits_can_share_a_span() {
        let source = "π abc";
        let change = |range, text: &str| Finding {
            code: "DOC102",
            severity: Default::default(),
            message: String::new(),
            primary: Span::new("note.md", source, range),
            related: None,
            help: String::new(),
            replacement: Some(text.to_owned()),
        };
        let first = change(3..5, "x");
        assert_eq!(updated(source, &[&first, &first]).unwrap(), "π xc");
        assert!(updated(source, &[&first, &change(3..5, "y")]).is_err());
        assert!(updated(source, &[&first, &change(4..6, "z")]).is_err());
    }
}
