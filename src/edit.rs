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
    diagnostic::{Finding, Report},
    rules::Fix,
};
use anyhow::{Result, bail, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    io::Write,
    path::Path,
};

fn encloses(outer: &Finding, inner: &Finding) -> bool {
    let a = &outer.primary;
    let b = &inner.primary;
    outer.code != inner.code
        && a.path == b.path
        && !b.bytes.is_empty()
        && a.bytes.start < b.bytes.start
        && b.bytes.end < a.bytes.end
}

// Reports are sorted by path, then start byte.
fn overlaps<'a>(
    outer: &'a Finding,
    following: impl Iterator<Item = &'a Finding>,
) -> impl Iterator<Item = &'a Finding> {
    following.take_while(move |inner| {
        inner.primary.path == outer.primary.path
            && inner.primary.bytes.start < outer.primary.bytes.end
    })
}

fn updated(source: &str, edits: &[&Finding]) -> Result<String> {
    let mut next = String::with_capacity(source.len());
    let mut offset = 0;
    let mut previous = None;
    // Keep a rule's related edits together while an enclosed change is applied.
    let deferred: BTreeSet<_> = edits
        .windows(2)
        .filter_map(|pair| encloses(pair[0], pair[1]).then_some(pair[0].code))
        .collect();
    for (i, edit) in edits.iter().enumerate() {
        let range = &edit.primary.bytes;
        let replacement = edit.replacement.as_deref().expect("only edits are grouped");
        if previous == Some((range, replacement)) {
            continue;
        }
        ensure!(
            (!range.is_empty() || !replacement.is_empty())
                && range.start >= offset
                && source.get(range.clone()).is_some(),
            "Invalid or conflicting edit for {}",
            location(edit)
        );
        if deferred.contains(edit.code)
            && overlaps(edit, edits[i + 1..].iter().copied()).all(|inner| encloses(edit, inner))
        {
            continue;
        }
        next.push_str(&source[offset..range.start]);
        next.push_str(replacement);
        offset = range.end;
        previous = Some((range, replacement));
    }
    next.push_str(&source[offset..]);
    Ok(next)
}

fn location(f: &Finding) -> String {
    let span = &f.primary;
    format!("{} at {}:{}:{}", f.code, span.path, span.line, span.column)
}

fn identity(f: &Finding) -> (&str, &str, &str, bool) {
    (&f.primary.path, f.code, &f.message, f.replacement.is_some())
}

fn check_preserved(
    report: &Report,
    next: &Report,
    eligible: impl Fn(&Finding) -> bool,
) -> Result<()> {
    // Only a nested edit can change the replacement text of a deferred migration.
    ensure!(
        next.skipped_inputs().eq(report.skipped_inputs()),
        "Recheck failed: edits changed the skipped inputs"
    );
    let unaffected = |f: &&Finding| !eligible(f);
    let mut before = report.diagnostics.iter();
    let mut remaining = next.diagnostics.iter().filter(unaffected);
    loop {
        match (before.find(unaffected), remaining.next()) {
            (None, None) => return Ok(()),
            (Some(a), Some(b))
                if identity(a) == identity(b)
                    && (a.replacement == b.replacement
                        || overlaps(a, before.clone())
                            .any(|inner| encloses(a, inner) && eligible(inner))) => {}
            (Some(a), Some(b)) => bail!(
                "Recheck failed: expected {}, found {}",
                location(a),
                location(b)
            ),
            (Some(a), None) => bail!("Recheck failed: edits removed {}", location(a)),
            (None, Some(b)) => bail!(
                "Recheck failed: edits exposed {} ({})",
                location(b),
                b.message
            ),
        }
    }
}

// Git reads a tab as a timestamp separator and CR/LF as the end of the header.
fn patch_path(side: char, path: &str) -> String {
    let special = |c: char| c.is_ascii_control() || matches!(c, '"' | '\\');
    if !path.contains(special) {
        return format!("{side}/{path}");
    }
    let mut quoted = format!("\"{side}/");
    for c in path.chars() {
        if special(c) {
            write!(quoted, "\\{:03o}", u32::from(c)).unwrap();
        } else {
            quoted.push(c);
        }
    }
    quoted.push('"');
    quoted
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
    for _ in 0..plan.settings.rules.len() {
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
        let next = plan.analyze(files)?;
        check_preserved(report, &next, eligible)?;
        after = Some(next);
    }
    let Some(mut after) = after else {
        return Ok(String::new());
    };
    if let Some(f) = after.diagnostics.iter().find(|f| eligible(f)) {
        bail!("Recheck failed: outstanding edit for {}", location(f));
    }

    let mut patch = String::new();
    let mut pending = Vec::new();
    for (path, original) in originals {
        let next = files.get_mut(&path).unwrap();
        if preview {
            let diff = similar::TextDiff::from_lines(&original, next.as_str());
            write!(
                patch,
                "{}",
                diff.unified_diff()
                    .header(&patch_path('a', &path), &patch_path('b', &path))
            )?;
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
    fn edits_accept_insertions_at_boundaries_but_reject_overlaps() {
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
        assert_eq!(
            updated(
                source,
                &[&change(0..2, "unicode"), &first, &change(5..6, "")]
            )
            .unwrap(),
            "unicode x"
        );
        assert_eq!(
            updated(source, &[&change(0..0, "a"), &change(0..0, "b"), &first]).unwrap(),
            "abπ xc"
        );
        assert!(updated(source, &[&first, &change(4..4, "x")]).is_err());
        assert!(updated(source, &[&change(0..0, "")]).is_err());
        let outer = change(0..5, "outer");
        let mut inner = change(3..4, "inner");
        inner.code = "DOC107";
        assert!(updated(source, &[&outer, &inner, &change(4..6, "crossing")]).is_err());
        for range in [0..1, 1..2, 0..7] {
            let mut invalid = change(0..2, "bad");
            invalid.primary.bytes = range;
            assert!(updated(source, &[&invalid]).is_err());
        }
    }
}
