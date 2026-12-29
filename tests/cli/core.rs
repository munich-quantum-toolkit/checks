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

const MIGRATE: &[&str] = &[
    "--select",
    "CORE",
    "--fix",
    "--allow-migration",
    "CORE102",
    "pyproject.toml",
];
const REQUIREMENTS: &str = r#"[build-system]
requires = ["cmake", "MQT_Core ~= 3.12.0"]

[project]
dependencies = ["mqt.core==3.12.*"]

[dependency-groups]
build = ["mqt-core~=3.12.2"]
"#;

#[test]
fn incompatible_core_lines_block_repairs_and_show_both_locations() {
    let dir = tempfile::tempdir().unwrap();
    let source = REQUIREMENTS.to_owned()
        + r#"
[tool.cibuildwheel.linux]
repair-wheel-command = "auditwheel repair --exclude libmqt-core-ir.so.3.10 {wheel}"
"#;
    let path = dir.path().join("pyproject.toml");
    for (input, lines) in [
        (source.replace("3.12.0", "3.11.0"), &[5, 8][..]),
        (
            source
                .replace("build = ", "Build = ")
                .replace("3.12.2", "3.11.2"),
            &[8],
        ),
    ] {
        fs::write(&path, &input).unwrap();
        let report = check_json(dir.path(), MIGRATE, 1);
        let found = report["diagnostics"].as_array().unwrap();
        assert_eq!(found.len(), lines.len());
        for (issue, &line) in found.iter().zip(lines) {
            assert_eq!(issue["code"], "CORE101");
            assert_eq!(issue["primary"]["line"], line);
            assert_eq!(issue["related"]["line"], 2);
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), input);
    }
}

#[test]
fn fixes_only_auditwheel_exclusions_including_toml_continuations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = (REQUIREMENTS.to_owned()
        + r#"
[tool.cibuildwheel.linux]
repair-wheel-command = [
  "echo --exclude libmqt-core-ir.so.3.9",
  """\
  auditwheel repair --exclude libmqt-core-ir.so.3.11 \
    --exclude \
    libmqt-core-dd.so.3.11 --exclude libexternal.so.3.9 {wheel}\
  """,
]

[[tool.cibuildwheel.overrides]]
select = "*-manylinux*"
repair-wheel-command = "auditwheel repair --exclude=libmqt-core-qasm.so.3.11 {wheel}"
"#)
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    check(dir.path(), &["--select", "CORE", "--fix"], 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    for _ in 0..2 {
        check_json(dir.path(), MIGRATE, 0);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            source.replace(".so.3.11", ".so.3.12")
        );
    }
}

#[test]
fn does_not_guess_a_core_abi_for_ambiguous_requirements_or_commands() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let input = REQUIREMENTS.to_owned()
        + r#"
[tool.cibuildwheel.linux]
repair-wheel-command = "auditwheel repair --exclude libmqt-core-ir.so.3.11 {wheel}"
"#;
    for (from, to) in [
        ("build = ", "Build = []\nbuild = "),
        ("3.12.2", "3.12.2\", \"mqt.core~=3.11.0"),
        ("3.12.2", "3.11.0; python_version < '3.12'"),
        ("mqt.core==3.12.*", "unrelated"),
        ("mqt.core==3.12.*", "mqt-core~=3.11"),
        (
            "mqt.core==3.12.*",
            "mqt-core==3.11.0; python_version > '3.12'",
        ),
        ("mqt.core==3.12.*", "mqt-core==3.11.0\", \"mqt-core==3.12.0"),
        ("repair --exclude", "repair {wheel} && echo --exclude"),
        ("repair --exclude", "show --exclude"),
        ("--exclude lib", "--only-plat lib"),
        (".so.3.11", ".so.*"),
        (".so.3.11", ".so.3.\\u0031\\u0031"),
        (".so.3.11", ".so"),
    ] {
        assert!(input.contains(from));
        fs::write(&path, input.replace(from, to)).unwrap();
        check(dir.path(), &["--select", "CORE", "--diff"], 0);
    }
    let new_core = input.replace("3.12.", "4.2.");
    fs::write(&path, &new_core).unwrap();
    let report = check_json(dir.path(), MIGRATE, 1);
    assert_eq!(report["diagnostics"][0]["code"], "CORE102");
    assert!(report["diagnostics"][0]["replacement"].is_null());
    assert_eq!(fs::read_to_string(path).unwrap(), new_core);
}
