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

use super::{Analysis, Check, Finding, Fix, Names, PATH, Result, Rule, Source};
use serde_json::{Value, value::RawValue};
use std::collections::{BTreeMap, BTreeSet};

pub const NONEMPTY: Rule = rule!(
    "CMAKE106",
    "empty-ctest-suite",
    Fix::Migration,
    Check::Configured {
        primary: &[PATH],
        configs: &[],
        run: check,
    },
);

pub const RETRY: Rule = rule!(
    "CMAKE107",
    "ctest-retry-until-pass",
    Fix::Migration,
    Check::Configured {
        primary: &[PATH],
        configs: &[],
        run: retries,
    },
);

fn retries(inputs: &Analysis) -> Result<Vec<Finding>> {
    let presets = inputs.presets()?;
    if presets.includes_files() {
        return Ok(vec![]);
    }
    let mut affected = presets
        .test_presets
        .0
        .iter()
        .enumerate()
        .filter(|(_, preset)| {
            let repeat = preset.execution.as_ref().and_then(|e| e.get("repeat"));
            repeat.is_some_and(|r| {
                r["mode"] == "until-pass" && r["count"].as_u64().is_some_and(|n| n > 1)
            })
        })
        .peekable();
    if affected.peek().is_none() {
        return Ok(vec![]);
    }
    let source = &inputs.files[PATH];
    let file = Source::new(PATH, source);
    let raw = raw_tests(source)?;
    affected
        .map(|(i, preset)| {
            let execution = fields(raw[i])?["execution"];
            let repeat = fields(execution)?["repeat"];
            // Version 10 permits a $comment inside the repeat object.
            let token = if fields(repeat)?.len() == 2 {
                remove_repeat(execution.get(), repeat.get())
            } else {
                None
            };
            Ok(Finding {
                code: RETRY.code,
                severity: Default::default(),
                primary: file.span(
                    source
                        .substr_range(token.unwrap_or(repeat.get()))
                        .unwrap()
                        .into(),
                ),
                related: None,
                message: format!(
                    "Test preset `{}` masks failures by retrying until a test passes",
                    preset.name
                ),
                help: "Remove `execution.repeat` and investigate intermittent failures separately"
                    .into(),
                replacement: token.map(|_| String::new()),
            })
        })
        .collect()
}

fn remove_repeat<'a>(object: &'a str, value: &str) -> Option<&'a str> {
    let span = object.substr_range(value)?;
    let before = object[..span.start]
        .trim_end()
        .strip_suffix(':')?
        .trim_end()
        .strip_suffix("\"repeat\"")?;
    if let Some(prefix) = before.trim_end().strip_suffix(',') {
        return Some(&object[prefix.len()..span.end]);
    }
    let end = object[span.end..]
        .trim_start()
        .strip_prefix(',')
        .map_or(span.end, |rest| object.len() - rest.trim_start().len());
    Some(&object[before.len()..end])
}

fn fields(raw: &RawValue) -> Result<BTreeMap<String, &RawValue>> {
    Ok(serde_json::from_str(raw.get())?)
}

fn raw_tests(source: &str) -> Result<Vec<&RawValue>> {
    let doc: BTreeMap<String, &RawValue> = serde_json::from_str(source)?;
    Ok(serde_json::from_str(doc["testPresets"].get())?)
}

impl Names {
    fn missing_action(&self, index: usize) -> Option<usize> {
        let mut pending = vec![index];
        let mut seen = BTreeSet::new();
        let mut owner = None;
        while let Some(i) = pending.pop() {
            if !seen.insert(i) {
                continue;
            }
            let preset = &self.0[i];
            if let Some(execution) = &preset.execution {
                if let Some(action) = execution.get("noTestsAction") {
                    return (action != "error").then_some(i);
                }
                owner.get_or_insert(i);
            }
            // Inheritance is per execution field. Earlier parents win conflicts.
            let parents = match &preset.inherits {
                Value::Null => continue,
                Value::Array(names) => names.as_slice(),
                name => std::slice::from_ref(name),
            };
            for parent in parents.iter().rev() {
                let name = parent.as_str()?;
                pending.push(self.0.iter().position(|p| p.name == name)?);
            }
        }
        Some(owner.unwrap_or(index))
    }
}

fn check(inputs: &Analysis) -> Result<Vec<Finding>> {
    let presets = inputs.presets()?;
    if presets.includes_files() {
        return Ok(vec![]);
    }
    let tests = &presets.test_presets;
    let mut groups = BTreeMap::<usize, Vec<&str>>::new();
    for (i, preset) in tests.0.iter().enumerate() {
        if !preset.hidden
            && let Some(target) = tests.missing_action(i)
        {
            groups.entry(target).or_default().push(&preset.name);
        }
    }
    if groups.is_empty() {
        return Ok(vec![]);
    }
    let source = &inputs.files[PATH];
    let file = Source::new(PATH, source);
    // Borrow the exact JSON tokens so edits preserve unrelated fields and whitespace.
    let raw = raw_tests(source)?;
    groups
        .into_iter()
        .map(|(i, names)| {
            let (token, text) = edit(raw[i])?;
            Ok(Finding {
                code: NONEMPTY.code,
                severity: Default::default(),
                primary: file.span(source.substr_range(token).unwrap().into()),
                related: None,
                message: format!(
                    "CTest can pass without running tests for `{}`",
                    names.join("`, `")
                ),
                help: format!(
                    "Set `execution.noTestsAction` to `error` in test preset `{}`",
                    tests.0[i].name
                ),
                replacement: Some(text),
            })
        })
        .collect()
}

fn edit(preset: &RawValue) -> Result<(&str, String)> {
    let (obj, setting, only_repeat) = if let Some(execution) = fields(preset)?.get("execution") {
        let options = fields(execution)?;
        if let Some(action) = options.get("noTestsAction") {
            return Ok((action.get(), r#""error""#.into()));
        }
        (
            execution.get(),
            r#""noTestsAction": "error""#,
            options.len() == 1 && options.contains_key("repeat"),
        )
    } else {
        (
            preset.get(),
            r#""execution": { "noTestsAction": "error" }"#,
            false,
        )
    };
    let inner = &obj[1..obj.len() - 1];
    let end = inner.trim_end().len();
    if end == 0 {
        // Reuse the gap on each side when deleting a retry emptied the object.
        let at = inner
            .rfind("\r\n")
            .or_else(|| inner.rfind('\n'))
            .unwrap_or(inner.len() / 2);
        return Ok((&inner[at..at], setting.to_string()));
    }
    let gap = &inner[..inner.len() - inner.trim_start().len()];
    let insertion = format!(",{gap}{setting}");
    if only_repeat {
        // Let the edit engine apply a nested retry removal before adding the first remaining key.
        let mut updated = obj.to_owned();
        updated.insert_str(end + 1, &insertion);
        return Ok((obj, updated));
    }
    Ok((&inner[end..end], insertion))
}
