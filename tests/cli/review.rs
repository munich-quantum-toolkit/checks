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

const WAIVERS: &str = r#"[tool.repo-review.ignore]
GH200 = "We use Renovate instead of Dependabot"
PC160 = "We use a mirror of crate-ci/typos"
"#;

#[test]
fn checks_named_replacements_on_either_input_and_honors_severity() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("pyproject.toml");
    fs::write(&project, WAIVERS).unwrap();
    let out = check(root, &["--select", "REV", "--json", "pyproject.toml"], 0);
    let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
    let found = parsed["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0]["code"], "REV101");
    assert_eq!(found[1]["code"], "REV102");
    assert!(
        found
            .iter()
            .all(|f| f["severity"] == "warning" && f["replacement"].is_null())
    );

    fs::write(
        &project,
        format!("{WAIVERS}\n[tool.mqt-checks.severity]\nREV101='error'\nREV102='error'"),
    )
    .unwrap();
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
fn ignores_unrelated_waivers_and_handles_embedded_prek() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("pyproject.toml");
    let other = "[tool.repo-review.ignore]\nGH200='no bot'\nPC160='custom-typoscript'\n";
    fs::write(&project, other).unwrap();
    fs::write(root.join("package.json"), "invalid").unwrap();
    let out = check(root, &["--select", "REV", "--json"], 0);
    let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(parsed["diagnostics"], serde_json::json!([]));
    fs::write(&project,format!("{WAIVERS}\n[tool.prek]\nrepos=[{{hooks=[{{id='typos'}}]}}]\n[tool.mqt-checks.severity]\nREV102='error'")).unwrap();
    check(root, &["--select", "REV102"], 0);
}
