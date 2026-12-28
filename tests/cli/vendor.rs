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

const VERSION: &str = "vendor/demo/1.0";
const HEADER: &str = "vendor/demo/1.0/include/demo.h";
const MANIFEST: &str = "vendor/demo/1.0/PROVENANCE.json";
const NOTICE: &str = "7b2cdf5b117d45f90e7c119ac143a1c8bf9f685ea26036bf28e8eac6543995d7";

#[test]
fn selects_one_snapshot_and_reports_each_drift_at_its_digest() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files = root.join(VERSION);
    fs::create_dir_all(files.join("include")).unwrap();
    fs::write(files.join("LICENSE"), "Example notice\r\n").unwrap();
    fs::write(root.join(HEADER), "// NOLINT\n").unwrap();
    fs::write(files.join("include/a.h"), "changed").unwrap();
    fs::write(files.join("API_SURFACE.json"), "[]").unwrap();
    let source = format!(
        r#"{{
        "embedded_version":"1.0",
        "files":{{"LICENSE":"{NOTICE}", "include/demo.h":"{NOTICE}", "include/a.h":"{NOTICE}"}}
    }}"#
    );
    fs::write(root.join(MANIFEST), &source).unwrap();
    fs::create_dir_all(root.join("vendor/demo/2.0")).unwrap();
    fs::write(root.join("vendor/demo/2.0/PROVENANCE.json"), "malformed").unwrap();

    fs::create_dir_all(root.join("vendor/demo/stubs")).unwrap();
    fs::write(
        root.join("vendor/demo/stubs/PROVENANCE.json"),
        "other format",
    )
    .unwrap();
    check(root, &["--select", "VENDOR", "vendor/demo/stubs"], 0);

    let result = check(
        root,
        &["--select", "ALL", "--strict", "--fix", "--json", HEADER],
        1,
    );
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(report["inputs"].as_array().unwrap().len(), 4);
    let issues = report["diagnostics"].as_array().unwrap();
    assert_eq!(issues.len(), 2);
    for (issue, (index, _)) in issues.iter().zip(source.match_indices(NOTICE).skip(1)) {
        assert_eq!(issue["code"], "VENDOR103");
        assert_eq!(issue["primary"]["path"], MANIFEST);
        assert_eq!(issue["primary"]["bytes"]["start"], index);
    }
    assert_eq!(fs::read_to_string(root.join(MANIFEST)).unwrap(), source);
    assert_eq!(
        fs::read_to_string(root.join(HEADER)).unwrap(),
        "// NOLINT\n"
    );

    fs::write(
        root.join("mqt-checks.toml"),
        "[per-file-ignores]\n\"vendor/**/include/*.h\" = [\"VENDOR103\"]",
    )
    .unwrap();
    check(root, &["--select", "VENDOR", MANIFEST], 0);
    fs::remove_file(root.join(HEADER)).unwrap();
    let missing = check(root, &["--select", "VENDOR", "--json", HEADER], 1);
    assert!(missing.contains("VENDOR102") && missing.contains("include/demo.h"));
}

#[cfg(unix)]
#[test]
fn never_follows_a_symlink_in_the_recorded_inventory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files = root.join(VERSION);
    fs::create_dir_all(files.join("include")).unwrap();
    fs::write(files.join("LICENSE"), "Example notice\n").unwrap();
    std::os::unix::fs::symlink(files.join("LICENSE"), root.join(HEADER)).unwrap();
    fs::write(root.join(MANIFEST),format!(r#"{{"embedded_version":"1.0","files":{{"include/demo.h":"{NOTICE}","LICENSE":"{NOTICE}"}}}}"#)).unwrap();
    let output = check(root, &["--select", "VENDOR", "--json", HEADER], 1);
    assert!(output.contains("VENDOR102") && output.contains("include/demo.h"));
}
