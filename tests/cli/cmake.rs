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

const PATH: &str = "cmake/ExternalDependencies.cmake";

#[test]
fn uses_the_fetched_tag_and_preserves_the_pin() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("cmake")).unwrap();
    let source = r#"# π
set(DEP_MINIMUM_VERSION 1.9)
set(DEP_VERSION "1.9.4" CACHE STRING "Advertised version")
if(NOT TARGET dep)
  SET(DEP_REV
      "0123456789abcdef0123456789abcdef01234567" # tag=v1.10.0
      CACHE STRING "Source revision")
  fetchcontent_declare(dep GIT_TAG "${DEP_REV}")
endif()
"#
    .replace('\n', "\r\n");
    let path = root.join(PATH);
    fs::write(&path, &source).unwrap();
    for target in [".", "cmake", PATH] {
        let out = check(
            root,
            &["--select", "CMAKE", "--json", "--strict", target],
            1,
        );
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
        let findings = report["diagnostics"].as_array().unwrap();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "CMAKE102");
        assert_eq!(findings[0]["primary"]["line"], 3);
        assert_eq!(findings[0]["related"]["line"], 6);
    }
    let diff = check(root, &["--select", "CMAKE102", "--diff"], 1);
    assert!(diff.contains("+set(DEP_VERSION \"1.10.0\""));
    check(root, &["--select", "ALL", "--fix"], 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    check(
        root,
        &[
            "--select",
            "CMAKE",
            "--fix",
            "--allow-migration",
            "CMAKE102",
        ],
        0,
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("1.9.4", "1.10.0")
    );
    assert!(check(root, &["--select", "CMAKE", "--diff"], 0).is_empty());

    let broken = source.replace("tag=v1.10.0", "tag=v1.8.9");
    fs::write(&path, &broken).unwrap();
    let report = check(
        root,
        &[
            "--select",
            "CMAKE",
            "--json",
            "--fix",
            "--allow-migration",
            "CMAKE102",
        ],
        1,
    );
    let data: serde_json::Value = serde_json::from_str(&report).unwrap();
    let findings = data["diagnostics"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["code"], "CMAKE101");
    assert_eq!(findings[0]["primary"]["line"], 6);
    assert_eq!(findings[0]["related"]["line"], 2);
    assert_eq!(fs::read_to_string(&path).unwrap(), broken);
}

#[test]
fn skips_ambiguous_defaults_and_ignores_lookalikes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("cmake")).unwrap();
    let path = root.join(PATH);
    let prefix = r#"set(DEP_MINIMUM_VERSION 2.0.0)
set(DEP_VERSION 2.0)
set(OTHER_REV v1.0.0)
message([=[set(DEP_REV v1.2)]=])
#[[set(DEP_REV v1.3)]]
"#;
    let declare = "FetchContent_Declare(dep GIT_TAG ${DEP_REV})";
    let args = ["--select", "CMAKE", "--strict", PATH];
    for (revision, status) in [
        ("set(DEP_REV v2.0)", 0),
        ("set(DEP_REV v1.10.2)", 1),
        ("set(DEP_REV main)", 2),
        ("set(DEP_REV ${TAG})", 2),
        ("set(DEP_REV v2.0-rc1)", 2),
        ("set(DEP_REV v2.0)\nset(DEP_REV v1.1)", 2),
        ("function(f)\nset(DEP_REV v1.0.0)\nendfunction()", 2),
    ] {
        fs::write(&path, format!("{prefix}{revision}\n{declare}\n")).unwrap();
        check(root, &args, status);
    }
    fs::write(&path, format!("{prefix}set(DEP_REV v1.2)\n# {declare}\n")).unwrap();
    check(root, &args, 0);
}
