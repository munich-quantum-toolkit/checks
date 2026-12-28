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

use super::{check, check_json, parse_json};
use std::fs;

#[test]
fn package_groups_resolve_across_includes_defaults_and_wheel_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("pyproject.toml");
    let source = r#"# π
[dependency-groups]
"Test-Base" = ["TEST.BASE"]
dev = [{ include-group = 'test__base' }]
[tool.uv]
default-groups = ["DEV"]
[tool.cibuildwheel]
test-groups = ["dev", "TEST.BASE"] # TEST.BASE
[tool.cibuildwheel.windows]
test-groups = "test-base  missing"
[[tool.cibuildwheel.overrides]]
select = "*-manylinux_*"
test-groups = ["TEST_base"]
[[tool.cibuildwheel.overrides]]
select = "*-win_arm64"
test-groups = []
"#
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let report = check_json(root, &["--select", "PKG"], 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 6);
    assert_eq!(report["diagnostics"][0]["related"]["line"], 3);
    let expected = source
        .replace("test__base", "Test-Base")
        .replace("\"DEV\"", "\"dev\"")
        .replace("\"dev\", \"TEST.BASE\"", "\"dev\", \"Test-Base\"")
        .replace("test-base  ", "Test-Base  ")
        .replace("TEST_base", "Test-Base");
    let after = check(
        root,
        &["--select", "ALL", "--fix", "--json", "pyproject.toml"],
        1,
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    let report = parse_json(&after);
    let missing = &report["diagnostics"][0];
    assert_eq!(missing["code"], "PKG101");
    assert_eq!(
        missing["primary"]["bytes"]["start"],
        expected.find("missing").unwrap()
    );
    assert_eq!(missing["related"]["line"], 2);
    assert!(missing["replacement"].is_null());
    assert!(check(root, &["--select", "PKG102", "--diff"], 0).is_empty());
}

#[test]
fn wheel_install_groups_must_belong_to_this_checkout() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source=r#"[dependency-groups]
test-base = []
[tool.cibuildwheel]
before-build = 'uv pip install --project "{package}" --group="TEST_BASE" --group missing' # TEST_BASE
before-test = "uv pip install --group other --project nested"
[tool.cibuildwheel.windows]
before-build = "uv pip install --group=other && echo done"
before-test = ["cd other", "uv pip install --group other"]
[[tool.cibuildwheel.overrides]]
select="*-linux*"
before-build = "uv pip install --group $GROUP"
before-test = "uv pip install --only-binary cryptography --group TEST.BASE"
"#.replace('\n',"\r\n");
    fs::write(&path, &source).unwrap();
    let args = ["--select", "PKG101,PKG102", "--fix"];
    let parsed = check_json(dir.path(), &args, 1);
    let issues = parsed["diagnostics"].as_array().unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0]["code"], "PKG101");
    assert!(issues[0]["message"].as_str().unwrap().contains("`missing`"));
    let expected = source
        .replace("\"TEST_BASE\"", "\"test-base\"")
        .replace("TEST.BASE", "test-base");
    assert_eq!(fs::read_to_string(path).unwrap(), expected);
    assert!(check(dir.path(), &["--select", "PKG102", "--diff"], 0).is_empty());
}

#[test]
fn python_classifiers_keep_supported_minors_and_review_ambiguous_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = "[project]
requires-python = '>=3.11.5'
classifiers = [
    'Programming Language :: Python :: 3.8', # explain
    'Programming Language :: Python :: 3.9',
    'Programming Language :: Python :: 3.10',
    'Programming Language :: Python :: 3.11',
]
"
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let args = ["--select", "PKG107", "--fix", "--allow-migration", "PKG107"];
    let parsed = check_json(dir.path(), &args, 1);
    let issues = parsed["diagnostics"].as_array().unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0]["related"]["line"], 2);
    assert!(issues[0]["replacement"].is_null());
    let expected=source.replace("    'Programming Language :: Python :: 3.9',\r\n    'Programming Language :: Python :: 3.10',\r\n","");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    let unsupported = source.replace("3.11.5", "3.12");
    fs::write(&path, &unsupported).unwrap();
    check_json(dir.path(), &args, 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), unsupported);
    fs::write(&path, source.replace("3.11.5", "3.11.5,<4")).unwrap();
    check_json(dir.path(), &args, 0);
}

#[test]
fn wheel_and_self_extras_resolve_only_against_static_project_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = r#"[project]
name = "mqt.example"
[project.optional-dependencies]
use-qpu = ["other[ignored]"]
all = ["MQT_example[Use.QPU, absent] ; python_version >= '3.11'", "mqt-example[elsewhere] @ file:///other"]
[tool.cibuildwheel]
test-extras = ["use_qpu"]
[tool.cibuildwheel.linux]
test-extras = "use-qpu,missing"
[[tool.cibuildwheel.overrides]]
select = "cp313-*"
test-extras = ["old"]
"#;
    fs::write(&path, source).unwrap();
    let parsed = check_json(dir.path(), &["--select", "PKG106", "--fix"], 1);
    let names: Vec<_> = parsed["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            let span = &d["primary"]["bytes"];
            &source
                [span["start"].as_u64().unwrap() as usize..span["end"].as_u64().unwrap() as usize]
        })
        .collect();
    assert_eq!(names, ["absent", "missing", "old"]);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    fs::write(&path, "[project]\nname='mqt-example'\ndynamic=['optional-dependencies']\n[tool.cibuildwheel]\ntest-extras=['generated']").unwrap();
    check(dir.path(), &["--select", "PKG106"], 0);
}

#[test]
fn group_cycles_resolve_aliases_but_allow_repeated_includes_and_diamonds() {
    let dir = tempfile::tempdir().unwrap();
    let source = r#"[dependency-groups]
a-base = [{include-group = "b"}, {include-group = "c"}]
b = [{include-group = "d"}, {include-group = "d"}]
c = [{include-group = "d"}]
d = [{include-group = "A__Base"}]
e = [{include-group = "e"}]
"bad name" = []
"#;
    fs::write(dir.path().join("pyproject.toml"), source).unwrap();
    let report = check_json(dir.path(), &["--select", "PKG103,PKG105"], 1);
    let diagnostics = report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 3);
    assert_eq!(diagnostics[0]["primary"]["line"], 5);
    assert_eq!(diagnostics[0]["related"]["line"], 2);
    assert_eq!(diagnostics[1]["primary"]["line"], 6);
    assert_eq!(diagnostics[1]["related"]["line"], 6);
    assert_eq!(diagnostics[2]["code"], "PKG103");
    assert_eq!(diagnostics[2]["primary"]["line"], 7);
}

#[test]
fn package_groups_require_a_unique_plain_reference() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = r#"
[dependency-groups]
base-group = []
base_group = []
test = []
[tool.uv]
default-groups = "all"
[tool.cibuildwheel]
test-groups = ["BASE.GROUP", "T\u0045ST", """TEST"""]
overrides = [{select = "*", test-groups = ["unlisted"]}]
[tool.other]
test-groups = ["unrelated"]
"#;
    fs::write(&path, source).unwrap();
    let result = check(dir.path(), &["--select", "PKG", "--fix", "--json"], 1);
    let report = parse_json(&result);
    let diagnostics = report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics[0]["code"], "PKG104");
    assert_eq!(diagnostics[0]["primary"]["line"], 4);
    assert_eq!(diagnostics[0]["related"]["line"], 3);
    assert_eq!(diagnostics[1]["code"], "PKG101");
    assert!(result.contains("unlisted"));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    fs::write(
        dir.path().join("mqt-checks.toml"),
        "[per-file-ignores]\n'pyproject.toml' = ['PKG']",
    )
    .unwrap();
    let report = check_json(dir.path(), &["--select", "ALL"], 1);
    let diagnostics = report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics[0]["code"], "LINT101");
    assert_eq!(diagnostics[1]["code"], "LINT102");
}

#[test]
fn devcontainer_uses_the_effective_uv_floor_and_one_literal_image() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = ".devcontainer/Dockerfile";
    fs::create_dir(root.join(".devcontainer")).unwrap();
    fs::write(
        root.join("pyproject.toml"),
        "[tool.uv]\nrequired-version = '>=0.9.9'",
    )
    .unwrap();
    let docker = root.join(path);
    let copy = "COPY --from=ghcr.io/astral-sh/uv:0.11.25 /uv /uvx /usr/local/bin/";
    let recipe = format!("FROM base\r\n# π\r\n{copy}\r\n");
    fs::write(&docker, &recipe).unwrap();
    check(root, &["--select", "PKG", path], 0);
    fs::write(root.join("uv.toml"), "required-version = '>=0.13.4'").unwrap();
    let report = check_json(root, &["--select", "PKG", "--fix", "uv.toml"], 1);
    assert_eq!(report["diagnostics"][0]["related"]["path"], "uv.toml");
    assert_eq!(fs::read_to_string(&docker).unwrap(), recipe);
    let args = [
        "--select",
        "PKG",
        "--fix",
        "--allow-migration",
        "PKG108",
        path,
    ];
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&docker).unwrap(),
        recipe.replace("0.11.25", "0.13.4")
    );
    for input in [
        recipe.replace("0.11.25", "0.13.5"),
        recipe.replace("0.11.25", "0.11.25@sha256:abc"),
        recipe.replace("0.11.25", "${UV_VERSION}"),
        format!("FROM build\n{recipe}"),
        format!("FROM base\nRUN <<EOF\n{copy}\nEOF\n"),
        format!("FROM base\nRUN echo \\\n# example\n{copy}\n"),
    ] {
        fs::write(&docker, &input).unwrap();
        check(root, &args, 0);
        assert_eq!(fs::read_to_string(&docker).unwrap(), input);
    }
}
