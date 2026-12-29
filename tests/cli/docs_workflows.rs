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

use super::{assert_contains, check_json};
use std::fs;

const USES: &str = "munich-quantum-toolkit/workflows/.github/workflows/reusable-docs.yml@v3.1.2";

#[test]
fn publisher_checks_exact_paths_without_reading_siblings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = ".github/workflows/publish.yml";
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let args = ["--select", "CI113,CI114", "--strict", "--fix", path];
    let job = format!("on: workflow_run\njobs:\n  publish:\n    uses: {USES}\n");
    fs::write(root.join(path), &job).unwrap();
    assert_contains(
        &check_json(root, &args, 1)["diagnostics"][0]["message"],
        ".github/workflows/ci.yml",
    );
    fs::write(root.join(".github/workflows/ci.yml"), [0xff]).unwrap();
    check_json(root, &args, 0);
    for value in [
        "'not json'",
        "'[23]'",
        "null",
        r#"'[".github/workflows/CI.yml"]'"#,
    ] {
        let source = format!("{job}    with:\n      build-workflows: {value}\n");
        fs::write(root.join(path), &source).unwrap();
        let report = check_json(root, &args, 1);
        assert_eq!(report["diagnostics"][0]["code"], "CI113");
        assert_eq!(fs::read_to_string(root.join(path)).unwrap(), source);
    }
    fs::write(
        root.join(path),
        format!("{job}    with:\n      build-workflows: ${{{{ inputs.paths }}}}\n"),
    )
    .unwrap();
    assert_contains(&check_json(root, &args, 2)["skipped"][0], "CI113 dynamic");
}

#[test]
fn builders_follow_workflow_events_and_session_aliases() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let path = root.join(".github/workflows/docs.yml");
    let script = root.join("noxfile.py");
    let args = ["--select", "CI114", "--strict", "noxfile.py"];
    for trigger in [
        "push",
        "[merge_group, workflow_dispatch]",
        "{ pull_request: {} }",
    ] {
        fs::write(
            &path,
            format!("on: {trigger}\njobs:\n  site:\n    uses: {USES}\n"),
        )
        .unwrap();
        fs::write(
            &script,
            "import nox as nx\n@nx.session(name='docs')\ndef site(session): pass\n",
        )
        .unwrap();
        check_json(root, &args, 0);
        fs::write(
            &script,
            "import nox\n@nox.session\ndef other(session): pass\n",
        )
        .unwrap();
        assert_contains(
            &check_json(root, &args, 1)["diagnostics"][0]["message"],
            "requires a Nox `docs` session",
        );
    }
    fs::write(
        &script,
        "import nox\n@nox.session(name=alias)\ndef site(session): pass\n",
    )
    .unwrap();
    assert_contains(&check_json(root, &args, 2)["skipped"][0], "CI114 dynamic");
    fs::write(
        &path,
        format!("on: workflow_call\njobs:\n  site:\n    uses: {USES}\n"),
    )
    .unwrap();
    check_json(root, &args, 0);
}
