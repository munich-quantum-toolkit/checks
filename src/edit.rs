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
    Plan, Sources,
    config::Settings,
    diagnostic::{Finding, Report},
    rules::Fix,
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

fn identity(f: &Finding) -> (&str, &str, &str, Option<&str>) {
    (
        &f.primary.path,
        f.code,
        &f.message,
        f.replacement.as_deref(),
    )
}

fn checked_permissions(path: &str, original: &str) -> Result<fs::Permissions> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && !meta.permissions().readonly() && fs::read_to_string(path)? == original,
        "Cannot safely update {path}"
    );
    Ok(meta.permissions())
}

/// Validate the entire batch before performing the first per-file replacement.
pub fn apply(
    plan: &Plan,
    report: &mut Report,
    files: &mut Sources,
    settings: &Settings,
    preview: bool,
    allowed: &[String],
) -> Result<String> {
    let eligible = |f: &Finding| match f.fix() {
        Fix::None => false,
        Fix::Safe => true,
        Fix::Migration => preview || allowed.iter().any(|s| s == f.code),
    };
    let mut originals = BTreeMap::new();
    let mut after = None;
    // A repair can unlock a different fix, such as sorting a now-valid PR section.
    // Bound the rounds by the selected rules and reject any outstanding edits below.
    for _ in 0..settings.rules.len() {
        let current = after.as_ref().unwrap_or(report);
        let mut groups = BTreeMap::new();
        for f in &current.diagnostics {
            if eligible(f) {
                groups
                    .entry(&f.primary.path)
                    .or_insert_with(Vec::new)
                    .push(f);
            }
        }
        if groups.is_empty() {
            break;
        }
        for (path, edits) in groups {
            let source = files.get_mut(path).unwrap();
            let next = updated(source, &edits)?;
            let original = std::mem::replace(source, next);
            originals.entry(path.clone()).or_insert(original);
        }
        let next = plan.analyze(settings, files)?;
        // Spans can shift, but unrelated findings and deferred migrations must survive.
        let unaffected = |f: &&Finding| !eligible(f);
        ensure!(
            next.skipped == report.skipped
                && report
                    .diagnostics
                    .iter()
                    .filter(unaffected)
                    .map(identity)
                    .eq(next.diagnostics.iter().filter(unaffected).map(identity)),
            "Recheck failed: edits changed unrelated findings"
        );
        after = Some(next);
    }
    let Some(mut after) = after else {
        return Ok(String::new());
    };
    ensure!(
        !after.diagnostics.iter().any(eligible),
        "Recheck failed: edits left fixes outstanding"
    );

    let mut patch = String::new();
    let mut pending = Vec::new();
    for (path, original) in originals {
        let next = files.get_mut(&path).unwrap();
        if preview {
            patch.push_str(
                &similar::TextDiff::from_lines(&original, next.as_str())
                    .unified_diff()
                    .header(&format!("a/{path}"), &format!("b/{path}"))
                    .to_string(),
            );
            *next = original;
            continue;
        }
        let p = Path::new(&path);
        let mut temp = tempfile::NamedTempFile::new_in(p.parent().unwrap())?;
        temp.write_all(next.as_bytes())?;
        let permissions = checked_permissions(&path, &original)?;
        temp.as_file().set_permissions(permissions.clone())?;
        // Close each handle now so large batches do not exhaust the file descriptor limit.
        pending.push((path, original, permissions, temp.into_temp_path()));
    }
    let batch = pending.len() > 1;
    for (path, original, permissions, temp) in pending {
        if batch {
            ensure!(
                checked_permissions(&path, &original)? == permissions,
                "Permissions changed for {path}"
            );
        }
        temp.persist(&path)?;
        after.changed.push(path);
    }
    if !preview {
        *report = after;
    }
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
