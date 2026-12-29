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

use super::check_json;
use std::fs;

const PATH: &str = ".github/workflows/test.yml";
const CALL: &str = "    uses: munich-quantum-toolkit/workflows/.github/workflows/reusable-change-detection.yml@v3.1.2";

#[track_caller]
fn run(source: &str, status: i32) -> (String, serde_json::Value) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(PATH);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, source).unwrap();
    let report = check_json(
        dir.path(),
        &["--select", "CI106,CI107", "--strict", "--fix"],
        status,
    );
    (fs::read_to_string(path).unwrap(), report)
}

#[test]
fn repairs_only_direct_builtin_keys() {
    let source = format!(
        r#"jobs:
  changes:
{CALL}
    with:
      extend-default-filters: |
        {{
          "CPP-Tests": ["Docs/**"],
          "Docs": []
        }}
      additional-filters: '{{"SDK": ["**", "!x"]}}'
"#
    );
    let corrected = source
        .replace("CPP-Tests", "cpp-tests")
        .replace("\"Docs\"", "\"docs\"");
    assert_eq!(run(&source, 0).0, corrected);
    assert_eq!(run(&corrected, 0).0, corrected);
    for value in [
        r#"&shared '{"Docs":[]}'"#,
        r#"'{"Docs":[],"docs":[]}'"#,
        r#"'{"Docs":["Docs"]}'"#,
        r#"'{"unknown":[]}'"#,
    ] {
        let input = format!(
            "jobs:\n  changes:\n{CALL}\n    with:\n      extend-default-filters: {value}\n"
        );
        assert_eq!(run(&input, 1).0, input);
    }
    let shared = source.replace("changes:", "changes: &shared") + "  copy: *shared\n";
    assert_eq!(run(&shared, 1).0, shared);
}

#[test]
fn rejects_duplicate_keys_blank_globs_and_overlapping_outputs() {
    for value in [
        r#"{"x":[],"x":[]}"#,
        r#"{"x_count":[],"X":[]}"#,
        r#"{"CD_count":[]}"#,
        r#"{"__proto__":[]}"#,
        r#"{"changes":[]}"#,
        r#"{"a b":[]}"#,
        r#"{"x":[" "]}"#,
        r#"{"x":"**"}"#,
        r#"{} []"#,
        "[]",
    ] {
        let input =
            format!("jobs:\n  changes:\n{CALL}\n    with:\n      additional-filters: '{value}'\n");
        let (after, result) = run(&input, 1);
        assert_eq!(after, input);
        assert_eq!(result["diagnostics"][0]["code"], "CI106");
    }
}

#[test]
fn follows_the_named_detection_job_and_skips_dynamic_filters() {
    let source = format!(
        r#"jobs:
  one:
{CALL}
    with:
      additional-filters: '{{"SDK":["sdk/**"]}}'
  two:
{CALL}
  three:
{CALL}
    with:
      additional-filters: ${{{{ inputs.paths }}}}
  test:
    needs: [one, two, three]
    if: >-
      contains(fromJSON(needs.one.outputs.matched-additional-filters), 'sdk') ||
      contains(fromJSON(needs.two.outputs.matched-additional-filters), 'sdk') ||
      contains(fromJSON(needs.two.outputs.matched-additional-filters), 'sdk') ||
      contains(fromJSON(needs.three.outputs.matched-additional-filters), 'sdk')
"#
    );
    let (after, report) = run(&source, 2);
    assert_eq!(after, source);
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0]["code"], "CI107");
    assert_eq!(found[1]["primary"]["line"], 17);
    assert_eq!(found[0]["primary"]["line"], 16);
    assert_eq!(found[0]["related"]["line"], 7);
    assert_eq!(report["skipped"].as_array().unwrap().len(), 2);
    run(&source.replace("munich-quantum-toolkit/", "example/"), 0);
}
