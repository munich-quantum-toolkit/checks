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
use std::fs;

fn gate(policy: &str) -> String {
    format!(
        r#"jobs:
  gate:
    needs: [lint, docs, tests]
    runs-on: ubuntu-slim
    steps:
      - uses: re-actors/alls-green@v1.3.0
        with:
          jobs: ${{{{ toJson(needs) }}}}
{policy}
"#
    )
}

fn run(source: &str, status: i32) -> (String, serde_json::Value) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".github/workflows/ci.yml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, source).unwrap();
    let out = check(
        dir.path(),
        &[
            "--select",
            "CI108,CI109",
            "--json",
            "--fix",
            "--allow-migration",
            "CI108",
        ],
        status,
    );
    (
        fs::read_to_string(path).unwrap(),
        serde_json::from_str(&out).unwrap(),
    )
}

#[test]
fn adds_a_condition_only_to_a_dedicated_job() {
    let source = gate("          allowed-skips: docs").replace("\n", "\r\n");
    let corrected = source.replace("    needs:", "    if: always()\r\n    needs:");
    assert_eq!(run(&source, 0).0, corrected);
    assert_eq!(run(&corrected, 0).0, corrected);
    for condition in ["if: ${{ !cancelled() }}", "if: false", "if:", "if: null"] {
        let custom = corrected.replace("if: always()", condition);
        assert_eq!(run(&custom, 0).0, custom);
    }
    let shared = source.replace("  gate:", "  gate: &shared");
    assert_eq!(run(&shared, 1).0, shared);
    for control in [
        source.replace("re-actors", "someone"),
        source.replace("toJson(needs)", "inputs.jobs"),
        source.replace("      - uses:", "      - run: make test\r\n      - uses:"),
    ] {
        assert_eq!(run(&control, 0).0, control);
    }
}

#[test]
fn checks_static_and_conditional_exceptions_against_direct_jobs() {
    let source = gate(
        r#"          allowed-failures: '["tests", "old", ""]'
          allowed-skips: >-
            ${{ github.event_name == 'pull_request' && 'docs, lint, test,' || '' }}
            ${{ inputs.skip && format('tests,{0} docs,', inputs.all && ' old-name,' || '') || '' }}"#,
    );
    let (after, report) = run(&source, 1);
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 3);
    for (diagnostic, expected) in found.iter().zip(["old", "test", "old-name"]) {
        assert_eq!(diagnostic["code"], "CI109");
        let span = &diagnostic["primary"]["bytes"];
        assert_eq!(
            &after
                [span["start"].as_u64().unwrap() as usize..span["end"].as_u64().unwrap() as usize],
            expected
        );
        assert_eq!(diagnostic["related"]["line"], 4);
    }
    let dynamic = gate(
        "          allowed-skips: tests-${{ inputs.kind }}\n          allowed-failures: ${{ inputs.jobs }}",
    );
    run(&dynamic, 0);
    run(&gate("          allowed-skips: docs, tests, lint, "), 0);
}
