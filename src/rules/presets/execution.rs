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

use super::{Analysis, Check, Fix, Names, PATH, Result, Rule, Source, Violation};
use anyhow::Context;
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

fn retry(preset: &super::Preset) -> Option<&serde_json::Map<String, Value>> {
    let repeat = preset.execution.as_ref()?.get("repeat")?.as_object()?;
    (repeat.get("mode")? == "until-pass" && repeat.get("count")?.as_u64()? > 1).then_some(repeat)
}

fn retries(file: &Source, inputs: &Analysis) -> Result<Vec<Violation>> {
    let presets = inputs.presets()?;
    if presets.includes_files() {
        return Ok(vec![]);
    }
    let mut affected = presets
        .test_presets
        .0
        .iter()
        .enumerate()
        .filter_map(|(i, preset)| Some((i, preset, retry(preset)?)))
        .peekable();
    if affected.peek().is_none() {
        return Ok(vec![]);
    }
    let raw = raw_tests(file.text)?;
    affected
        .map(|(i, preset, options)| {
            let execution = fields(raw[i])?["execution"];
            let repeat = fields(execution)?["repeat"];
            // Version 10 permits a $comment inside the repeat object.
            let token = if options.len() == 2 {
                remove_repeat(execution.get(), repeat.get())
            } else {
                None
            };
            Ok(Violation {
                primary: file.span_of(token.unwrap_or(repeat.get())),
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
        return Some(&object[prefix.trim_end().len()..span.end]);
    }
    let end = object[span.end..]
        .trim_start()
        .strip_prefix(',')
        .map_or(span.end, |rest| object.len() - rest.trim_start().len());
    Some(&object[before.len()..end])
}

fn fields(raw: &RawValue) -> Result<BTreeMap<String, &RawValue>> {
    serde_json::from_str(raw.get()).context(PATH)
}

fn raw_tests(source: &str) -> Result<Vec<&RawValue>> {
    #[derive(serde::Deserialize)]
    struct Tests<'a> {
        #[serde(borrow, rename = "testPresets")]
        presets: Vec<&'a RawValue>,
    }
    Ok(serde_json::from_str::<Tests>(source)?.presets)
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

fn check(file: &Source, inputs: &Analysis) -> Result<Vec<Violation>> {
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
    // Borrow the exact JSON tokens so edits preserve unrelated fields and whitespace.
    let raw = raw_tests(file.text)?;
    groups
        .into_iter()
        .map(|(i, names)| {
            let removable = retry(&tests.0[i]).is_some_and(|options| options.len() == 2);
            let (token, text) = edit(raw[i], removable)?;
            Ok(Violation {
                primary: file.span_of(token),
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

fn edit(preset: &RawValue, removable: bool) -> Result<(&str, String)> {
    let (obj, setting, only_repeat) = if let Some(execution) = fields(preset)?.get("execution") {
        let options = fields(execution)?;
        if let Some(action) = options.get("noTestsAction") {
            return Ok((action.get(), r#""error""#.into()));
        }
        (
            execution.get(),
            r#""noTestsAction": "error""#,
            removable && options.len() == 1,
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
        let at = gap_index(inner);
        return Ok((&inner[at..at], setting.to_string()));
    }
    let indent = &inner[..inner.len() - inner.trim_start().len()];
    if only_repeat {
        // A nested removal joins both gaps. Use the same split in either approval order.
        let gap = format!("{indent}{}", &inner[end..]);
        let (left, right) = gap.split_at(gap_index(&gap));
        let repeat = inner.trim();
        return Ok((obj, format!("{{{left}{repeat},{left}{setting}{right}}}")));
    }
    Ok((&inner[end..end], format!(",{indent}{setting}")))
}

fn gap_index(gap: &str) -> usize {
    gap.rfind('\n')
        .map_or(gap.len() / 2, |i| gap[..i].trim_end_matches('\r').len())
}
