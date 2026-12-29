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

use super::{assert_contains, check, check_json};
use serde_json::json;
use std::fs;

const WORKFLOW: &str = ".github/workflows/test.yml";
const PRESETS: &str = "CMakePresets.json";
const CPP: &str = "munich-quantum-toolkit/workflows/.github/workflows/reusable-cpp-";

#[test]
fn project_markers_only_need_parsing_for_a_scheduled_guide() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("CMakeLists.txt"), "project(\n").unwrap();
    let args = ["--select", "CMAKE104,CMAKE105,REV101", "--strict"];
    check(root, &args, 1);
    fs::write(root.join("README.md"), "Use CMake >=3.28.").unwrap();
    check(root, &["--select", "CMAKE105,REV101", "--strict"], 1);
    let report = check_json(root, &args, 2);
    assert_eq!(report["skipped"], json!(["Cannot parse CMakeLists.txt"]));
}

#[test]
fn projects_need_shared_presets_even_without_workflows() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = "CMakeLists.txt";
    let args = ["--select", "CMAKE105", "--strict"];
    fs::write(
        root.join(project),
        "cmake_minimum_required(VERSION 3.28)\nproject(example)\n",
    )
    .unwrap();
    let absent = check_json(root, &args, 1);
    assert_eq!(absent["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(absent["diagnostics"][0]["primary"]["path"], project);
    let list = json!([{"name":"debug"},{"name":"release"},{"name":"coverage"},{"name":"lint"}]);
    let mut presets =
        json!({"version":3,"configurePresets":list,"buildPresets":list,"testPresets":list});
    presets["testPresets"].as_array_mut().unwrap().pop();
    fs::write(root.join(PRESETS), presets.to_string()).unwrap();
    check(root, &args, 0);
    presets["testPresets"][1]["hidden"] = json!(true);
    fs::write(root.join(PRESETS), presets.to_string()).unwrap();
    for path in [project, PRESETS] {
        let report = check_json(root, &["--select", "CMAKE105", path], 1);
        let finding = &report["diagnostics"][0];
        assert_eq!(finding["primary"]["path"], PRESETS);
        assert_contains(&finding["message"], "release");
    }
    presets["include"] = json!(["platform.json"]);
    fs::write(root.join(PRESETS), presets.to_string()).unwrap();
    check(root, &args, 0);
    fs::remove_file(root.join(project)).unwrap();
    fs::write(root.join(PRESETS), "{}").unwrap();
    check(root, &args, 0);
}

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
        let report = check_json(root, &["--select", "CI110", input], 1);
        let hits = report["diagnostics"].as_array().unwrap();
        assert_eq!(hits.len(), 2);
        assert_contains(&hits[0]["message"], "`debug` for test");
        assert_contains(&hits[1]["message"], "`coverage` for configure, build, test");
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

#[test]
fn empty_test_policy_respects_overrides_and_fixes_a_shared_preset_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join(PRESETS);
    let source = r#"{"version":3,"testPresets":[
  {"name":"base","hidden":true,"execution":{"timeout":600}},
  {"name":"strict","hidden":true,"execution":{"noTestsAction":"error"}},
  {"name":"debug","inherits":"base"},
  {"name":"release","inherits":"debug"},
  {"name":"override","inherits":"strict","execution":{"noTestsAction":"ignore"}},
  {"name":"coverage","inherits":["base","strict"],"execution":{"timeout":300}},
  {"name":"fresh"},
  {"name":"unused","hidden":true,"execution":{}}
]}"#;
    fs::write(&file, source).unwrap();
    let report = check_json(root, &["--select", "CMAKE106", "--fix", PRESETS], 1);
    let warnings = report["diagnostics"].as_array().unwrap();
    assert_eq!(warnings.len(), 3);
    assert_eq!(warnings[0]["primary"]["line"], 2);
    assert_contains(&warnings[0]["message"], "release");
    assert_eq!(fs::read_to_string(&file).unwrap(), source);
    check(
        root,
        &[
            "--select",
            "CMAKE106",
            "--fix",
            "--allow-migration",
            "CMAKE106",
        ],
        0,
    );
    let mut expected = serde_json::from_str::<serde_json::Value>(source).unwrap();
    for index in [0, 4, 6] {
        expected["testPresets"][index]["execution"]["noTestsAction"] = json!("error");
    }
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(&file).unwrap()).unwrap(),
        expected
    );
    for valid in [
        r#"{"testPresets":[{"name":"base","hidden":true,"execution":{"timeout":1}},{"name":"child","inherits":"base","execution":{"noTestsAction":"error"}}]}"#,
        r#"{"include":["shared.json"],"testPresets":[{"name":"debug","inherits":"included"}]}"#,
    ] {
        fs::write(&file, valid).unwrap();
        check(root, &["--select", "CMAKE106"], 0);
    }
}

#[test]
fn ctest_retries_and_empty_selections_converge_in_both_orders() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join(PRESETS);
    let source = r#"{"version":3,"testPresets":[
  {"name":"base","hidden":true,"execution":{"repeat":{"mode":"until-pass","count":3},"timeout":60}},
  {"name":"debug","inherits":"base"},
  {"name":"local","execution":{ "repeat": { "mode": "until-pass", "count": 2 } }},
  {"name":"tight","execution":{  "repeat":{"mode":"until-pass","count":2}}},
  {"name":"last","execution":{"jobs":2 , "repeat":{"mode":"until-pass","count":2}}},
  {"name":"stress","execution":{"repeat":{"mode":"until-fail","count":4}}},
  {"name":"timeout","execution":{"repeat":{"mode":"after-timeout","count":2}}},
  {"name":"once","execution":{"repeat":{"mode":"until-pass","count":1}}}
]}"#;
    fs::write(&file, source).unwrap();
    let report = check_json(root, &["--select", "CMAKE107", "--fix"], 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 4);
    assert_eq!(fs::read_to_string(&file).unwrap(), source);
    let fixed = super::migrate_in_both_orders(&file, source, "CMAKE106", "CMAKE107");
    assert_eq!(fixed.matches("until-pass").count(), 1);
    assert!(fixed.contains(r#""timeout":60"#));
    assert!(fixed.contains("until-fail") && fixed.contains("after-timeout"));
    let documented = r#"{"version":10,"testPresets":[{"name":"tests","execution":{"repeat":{"mode":"until-pass","count":2,"$comment":"rationale"}}}]}"#;
    fs::write(&file, documented).unwrap();
    let result = check_json(
        root,
        &[
            "--select",
            "CMAKE107",
            "--fix",
            "--allow-migration",
            "CMAKE107",
        ],
        1,
    );
    assert!(result["diagnostics"][0]["replacement"].is_null());
    assert_eq!(fs::read_to_string(&file).unwrap(), documented);
    fs::write(
        &file,
        r#"{"testPresets":[{"name":"tests","execution":false}]}"#,
    )
    .unwrap();
    super::check_error(root, &["--select", "CMAKE106"], PRESETS);
}
