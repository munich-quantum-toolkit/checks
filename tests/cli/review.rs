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

use super::{check, check_json};
use std::fs;

const WAIVERS: &str = r#"[tool.repo-review.ignore]
GH200 = "We use Renovate instead of Dependabot"
PC160 = "We use a mirror of crate-ci/typos"
"#;

#[test]
fn checks_named_replacements_on_either_input_and_honors_severity() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("pyproject.toml");
    fs::write(
        &project,
        format!("{WAIVERS}\n[tool.mqt-checks.severity]\nREV101='warning'\nREV102='warning'"),
    )
    .unwrap();
    let parsed = check_json(root, &["--select", "REV", "pyproject.toml"], 0);
    let found = parsed["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0]["code"], "REV101");
    assert_eq!(found[1]["code"], "REV102");
    assert!(
        found
            .iter()
            .all(|f| f["severity"] == "warning" && f["replacement"].is_null())
    );

    fs::write(&project, WAIVERS).unwrap();
    let package = root.join("package.json");
    fs::write(&package, r#"{"scripts":{"renovate":"noop"}}"#).unwrap();
    check(root, &["--select", "REV", "package.json"], 1);
    fs::write(&package, r#"{"renovate":{}}"#).unwrap();
    check(root, &["--select", "REV", "package.json"], 0);
    fs::create_dir(root.join(".github")).unwrap();
    let config = root.join(".github/renovate.json5");
    fs::write(&config, "\n").unwrap();
    check(root, &["--select", "REV", ".github"], 1);
    fs::write(config, "{ extends: ['config:recommended'] }").unwrap();

    let hooks = root.join(".pre-commit-config.yaml");
    fs::write(&hooks, "repos: [{repo: local, hooks: [{id: typos-extra}]}]").unwrap();
    check(root, &["--select", "REV", ".pre-commit-config.yaml"], 1);
    fs::write(
        &hooks,
        "repos: [{repo: local, hooks: [{id: spell, alias: typos}]}]",
    )
    .unwrap();
    check(root, &["--select", "REV"], 0);
    fs::write(root.join("prek.toml"), "repos=[]").unwrap();
    check(root, &["--select", "REV", "prek.toml"], 1);
}

#[test]
fn ignores_unrelated_typos_waivers_and_handles_embedded_prek() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("pyproject.toml");
    let other = "[tool.repo-review.ignore]\nGH200='no bot'\nPC160='custom-typoscript'\n";
    fs::write(&project, other).unwrap();
    fs::write(root.join("package.json"), "invalid").unwrap();
    let parsed = check_json(root, &["--select", "REV102"], 0);
    assert_eq!(parsed["diagnostics"], serde_json::json!([]));
    fs::write(
        &project,
        format!("{WAIVERS}\n[tool.prek]\nrepos=[{{hooks=[{{id='typos'}}]}}]"),
    )
    .unwrap();
    check(root, &["--select", "REV102"], 0);
}

#[test]
fn renovate_is_required_without_a_repo_review_waiver() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let args = ["--select", "REV101"];
    for (name, data) in [
        ("README.md", "# Project"),
        ("CMakeLists.txt", "project(example)"),
        ("package.json", "{}"),
        (
            "pyproject.toml",
            "[tool.repo-review.ignore]\nGH200 = 'no bot'",
        ),
    ] {
        fs::write(root.join(name), data).unwrap();
        let report = check_json(root, &args, 1);
        assert_eq!(report["diagnostics"][0]["primary"]["path"], name);
        assert!(report["diagnostics"][0]["replacement"].is_null());
        fs::write(root.join("renovate.json"), "{}").unwrap();
        check(root, &args, 0);
        fs::remove_file(root.join("renovate.json")).unwrap();
        fs::remove_file(root.join(name)).unwrap();
    }
}

#[test]
fn add_waivers_only_for_configured_tools() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("pyproject.toml");
    let args = [
        "--select",
        "REV101,DOC101",
        "--fix",
        "--allow-migration",
        "REV101,DOC101",
    ];
    fs::write(&project, "[tool.repo-review.ignore]\n").unwrap();
    check(
        root,
        &["--select", "REV101", "--fix", "--allow-migration", "REV101"],
        1,
    );
    assert_eq!(
        fs::read_to_string(&project).unwrap(),
        "[tool.repo-review.ignore]\n"
    );
    fs::write(
        root.join(".renovaterc.json5"),
        "{extends: ['config:recommended']}",
    )
    .unwrap();
    for config in [
        "[tool.repo-review.ignore]",
        "[tool.repo-review]",
        "[tool.repo-review]\nignore.X='other'",
    ] {
        fs::write(&project, config).unwrap();
        check(root, &args, 0);
        let got = fs::read_to_string(&project).unwrap();
        assert!(got.contains("GH200 = \"We use Renovate instead of Dependabot\""));
        assert!(got.contains("PC170 = \"Documentation uses MyST Markdown\""));
        check(root, &args, 0);
        assert_eq!(fs::read_to_string(&project).unwrap(), got);
    }
}

#[cfg(unix)]
#[test]
fn profile_readme_links_need_no_file_access() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("profile")).unwrap();
    fs::write(root.join("profile/README.md"), "# Profile").unwrap();
    std::os::unix::fs::symlink("profile/README.md", root.join("README.md")).unwrap();
    fs::write(root.join(".pre-commit-config.yaml"), "repos: []").unwrap();
    let output = check_json(root, &["--select", "REV101"], 1);
    assert_eq!(
        output["inputs"],
        serde_json::json!([".pre-commit-config.yaml"])
    );
}
