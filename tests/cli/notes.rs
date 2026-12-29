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

const JOB: &str = "jobs:
  release:
    uses: munich-quantum-toolkit/workflows/.github/workflows/reusable-github-release.yml@v3.1.2
    with:";

#[test]
fn guide_migration_preserves_existing_choices_and_line_endings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join(".github/workflows/cd.yml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(root.join("UPGRADING.md"), "Guide").unwrap();
    fs::write(root.join("CHANGELOG.md"), "Notes").unwrap();
    let args = [
        "--select",
        "CI111,CI112",
        "--strict",
        "--fix",
        "--allow-migration",
        "CI112",
        "UPGRADING.md",
    ];
    for input in [
        "has-changelog: false",
        "has-changelog: ${{ inputs.history }}",
        "has-upgrade-guide: false",
        "has-upgrade-guide: ${{ inputs.guide }}",
        "has-upgrade-guide:",
    ] {
        let yaml = format!("{JOB}\n      {input}\n      version: 1.0.0\n");
        fs::write(&path, &yaml).unwrap();
        let report = check_json(root, &args, 0);
        assert_eq!(report["diagnostics"], serde_json::json!([]));
        assert_eq!(fs::read_to_string(&path).unwrap(), yaml);
    }
    let source = format!("{JOB}\n      version: 1.0.0 # release\n").replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    check_json(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("version:", "has-upgrade-guide: true\r\n      version:")
    );
}

#[test]
fn broken_links_and_inline_inputs_stay_manual() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join(".github/workflows/cd.yml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let source = format!("{JOB} {{version: 1.0.0, has-upgrade-guide: true}}\n");
    fs::write(&path, &source).unwrap();
    let args = [
        "--select",
        "CI111,CI112",
        "--strict",
        "--fix",
        "--allow-migration",
        "CI112",
    ];
    let broken = check_json(root, &args, 1);
    for (i, document) in ["CHANGELOG.md", "UPGRADING.md"].into_iter().enumerate() {
        let issue = &broken["diagnostics"][i];
        assert_contains(&issue["message"], &format!("missing `{document}`"));
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    fs::write(root.join("UPGRADING.md"), "Guide").unwrap();
    fs::write(root.join("CHANGELOG.md"), "Notes").unwrap();
    let inline = format!("{JOB} {{version: 1.0.0}}\n");
    fs::write(&path, &inline).unwrap();
    let after = check_json(root, &args, 1);
    assert_contains(
        &after["diagnostics"][0]["message"],
        "omits the upgrade guide",
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), inline);
}
