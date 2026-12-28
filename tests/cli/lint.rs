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

#[test]
fn lint_policy_follows_tool_precedence_and_preserves_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = "[tool.ruff.lint]\nselect = ['ALL']\n[tool.ty.rules]\nall = 'error'\n";
    fs::write(root.join("pyproject.toml"), project).unwrap();
    let base = "[lint]\nselect = ['F']\n";
    fs::write(root.join("ruff.toml"), base).unwrap();
    let ruff = "[lint]\r\nextend-select = [\r\n  'B', # bugbear\r\n]\r\nignore = ['B006']\r\n";
    fs::write(root.join(".ruff.toml"), ruff).unwrap();
    let ty = "[terminal] # loud\r\nerror-on-warning=true\r\n";
    fs::write(root.join("ty.toml"), ty).unwrap();
    let report = check_json(
        root,
        &["--select", "LINT", "--strict", "--fix", "pyproject.toml"],
        0,
    );
    assert_eq!(
        report["inputs"],
        serde_json::json!([".ruff.toml", "ty.toml"])
    );
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 2);
    check(
        root,
        &[
            "--select",
            "LINT",
            "--fix",
            "--allow-migration",
            "LINT101,LINT102",
        ],
        0,
    );
    assert_eq!(
        fs::read_to_string(root.join(".ruff.toml")).unwrap(),
        ruff.replace("'B',", "\"ALL\",\r\n  'B',")
    );
    assert_eq!(
        fs::read_to_string(root.join("ty.toml")).unwrap(),
        format!("[rules]\r\nall = \"error\"\r\n\r\n{ty}")
    );
    assert_eq!(fs::read_to_string(root.join("ruff.toml")).unwrap(), base);
    assert_eq!(
        fs::read_to_string(root.join("pyproject.toml")).unwrap(),
        project
    );
    fs::write(
        root.join(".ruff.toml"),
        "extend='ruff.toml'\n[lint]\nselect=['F']",
    )
    .unwrap();
    assert!(check(root, &["--select", "LINT", "--diff"], 0).is_empty());
}

#[test]
fn blanket_ruff_ignore_requires_review_even_when_all_is_selected() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("ruff.toml"),
        "[lint]\nselect = ['ALL']\nignore = ['ALL']",
    )
    .unwrap();
    let report = check_json(dir.path(), &["--select", "LINT101"], 0);
    assert_eq!(report["diagnostics"][0]["code"], "LINT101");
    assert!(report["diagnostics"][0]["replacement"].is_null());
}
