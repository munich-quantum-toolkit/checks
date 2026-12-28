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

use super::check;
use serde_json::json;
use std::fs;

const WORKFLOW: &str = ".github/workflows/test.yml";
const PRESETS: &str = "CMakePresets.json";
const CPP: &str = "munich-quantum-toolkit/workflows/.github/workflows/reusable-cpp-";

#[test]
fn uses_each_workflows_stages_and_literal_matrix_entries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let source = format!(
        r#"jobs:
  test:
    uses: {CPP}tests-windows.yml@v3.1.2
    strategy:
      matrix:
        preset: [release]
        include: [{{preset: debug}}, {{preset: debug}}]
    with:
      preset-name: ${{{{ matrix.preset }}}}
  coverage:
    uses: {CPP}coverage.yml@v3.1.2
  lint:
    uses: {CPP}linter.yml@v3.1.2
"#
    );
    fs::write(root.join(WORKFLOW), &source).unwrap();
    fs::write(
        root.join(PRESETS),
        r#"{
        "configurePresets":[{"name":"release"},{"name":"debug"},{"name":"lint"}],
        "buildPresets":[{"name":"release"},{"name":"debug"}],
        "testPresets":[{"name":"release"},{"name":"debug","hidden":true}]
    }"#,
    )
    .unwrap();
    for input in [PRESETS, WORKFLOW] {
        let out = check(root, &["--select", "CI110", "--json", input], 1);
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
        let hits = report["diagnostics"].as_array().unwrap();
        assert_eq!(hits.len(), 2);
        assert!(
            hits[0]["message"]
                .as_str()
                .unwrap()
                .contains("`debug` for test")
        );
        assert!(
            hits[1]["message"]
                .as_str()
                .unwrap()
                .contains("`coverage` for configure, build, test")
        );
        assert!(hits.iter().all(|h| h["replacement"].is_null()));
    }
}

#[test]
fn never_guesses_ambiguous_names_or_edits_shared_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    for (name, extra, status) in [
        ("Debug", json!({"include":["other.json"]}), 2),
        ("${{ inputs.preset }}", json!({}), 2),
        ("&name Debug", json!({}), 1),
        (r#""De\u0062ug""#, json!({}), 1),
        (
            "Debug",
            json!({"buildPresets":[{"name":"DEBUG"},{"name":"debug"}]}),
            1,
        ),
    ] {
        let source = format!(
            "jobs:\n  test:\n    uses: {CPP}tests-macos.yml@v3.1.2\n    with:\n      preset-name: {name}\n"
        );
        fs::write(root.join(WORKFLOW), &source).unwrap();
        let mut presets = json!({
            "configurePresets":[{"name":"debug"}],
            "buildPresets":[{"name":"debug"}],
            "testPresets":[{"name":"debug"}]
        });
        presets
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        fs::write(root.join(PRESETS), presets.to_string()).unwrap();
        check(
            root,
            &[
                "--strict",
                "--select",
                "CI110",
                "--fix",
                "--allow-migration",
                "CI110",
            ],
            status,
        );
        assert_eq!(fs::read_to_string(root.join(WORKFLOW)).unwrap(), source);
    }
}
