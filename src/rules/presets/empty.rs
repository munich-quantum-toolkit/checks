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

pub const RULE: Rule = rule!(
    "CMAKE106",
    "empty-ctest-suite",
    Fix::Migration,
    Check::Configured {
        primary: &[PATH],
        configs: &[],
        run: check,
    },
);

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
    let doc: BTreeMap<String, &RawValue> = serde_json::from_str(source)?;
    let raw: Vec<&RawValue> = serde_json::from_str(doc["testPresets"].get())?;
    groups
        .into_iter()
        .map(|(i, names)| {
            let (token, text) = edit(raw[i])?;
            Ok(Finding {
                code: RULE.code,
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
    let fields: BTreeMap<String, &RawValue> = serde_json::from_str(preset.get())?;
    let (obj, setting) = if let Some(execution) = fields.get("execution") {
        let options: BTreeMap<String, &RawValue> = serde_json::from_str(execution.get())?;
        if let Some(action) = options.get("noTestsAction") {
            return Ok((action.get(), r#""error""#.into()));
        }
        (execution.get(), r#""noTestsAction": "error""#)
    } else {
        (preset.get(), r#""execution": { "noTestsAction": "error" }"#)
    };
    let inner = &obj[1..obj.len() - 1];
    let end = inner.trim_end().len();
    let gap = &inner[..inner.len() - inner.trim_start().len()];
    let comma = if end == 0 { "" } else { "," };
    Ok((&inner[end..end], format!("{comma}{gap}{setting}")))
}
