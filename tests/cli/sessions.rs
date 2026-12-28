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

const PATH: &str = ".github/workflows/test.yml";
const CALL: &str =
    "    uses: munich-quantum-toolkit/workflows/.github/workflows/reusable-python-tests.yml@v3.1.2";

fn migrate(root: &std::path::Path, rules: &str, status: i32) -> String {
    check(
        root,
        &[
            "--select",
            rules,
            "--strict",
            "--fix",
            "--allow-migration",
            "CI104",
            "--json",
        ],
        status,
    )
}

fn project(nox: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".github/workflows")).unwrap();
    fs::write(dir.path().join("noxfile.py"), nox).unwrap();
    dir
}

#[test]
fn excluded_dependencies_are_neither_planned_nor_treated_as_missing() {
    let dir = project("mqt.nox.tests(session)");
    let root = dir.path();
    fs::write(root.join(PATH), format!("jobs:\n  tests:\n{CALL}\n")).unwrap();
    let report: serde_json::Value =
        serde_json::from_str(&check(root, &["--select", "NOX101", "--json"], 1)).unwrap();
    assert_eq!(report["inputs"], serde_json::json!(["noxfile.py"]));

    fs::write(root.join("pyproject.toml"), "[project]").unwrap();
    fs::write(
        root.join("mqt-checks.toml"),
        "exclude=['pyproject.toml']\n[per-file-ignores]\n'noxfile.py'=['CI105']",
    )
    .unwrap();
    let output = check(root, &["--select", "NOX101,CI105", "--strict", "--json"], 0);
    let report: serde_json::Value = serde_json::from_str(&output).unwrap();
    assert_eq!(report["inputs"], serde_json::json!([]));
}

#[test]
fn wraps_only_direct_names_and_preserves_unrelated_diagnostics() {
    let dir = project("@nox.session\ndef tests(s): pass");
    let path = dir.path().join(PATH);
    let source = format!(
        "jobs:\n  draft:\n{CALL}\n    with:\n      sessions: 'tests' # π\n      draft-sessions: typo-3.14\n"
    ).replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    check(dir.path(), &["--select", "CI", "--fix"], 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let expected = source
        .replace("'tests'", "'[\"tests\"]'")
        .replace("typo-3.14", "'[\"typo-3.14\"]'");
    for _ in 0..2 {
        let report = migrate(dir.path(), "CI104,CI105", 1);
        assert!(report.contains("CI105") && report.contains("typo-3.14"));
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
}

#[test]
fn invalid_lists_and_shared_values_stay_intact() {
    let dir = project("invalid(");
    let path = dir.path().join(PATH);
    for value in [
        "'[]'",
        "'[1]'",
        "'[\" \"]'",
        "'[\"-s\"]'",
        "tests, minimums",
        "[tests]",
        "&shared tests",
        "*shared",
        "|-\n        tests",
    ] {
        let anchor = if value == "*shared" {
            "name: &shared tests\n"
        } else {
            ""
        };
        let source =
            format!("{anchor}jobs:\n  test:\n{CALL}\n    with:\n      sessions: {value}\n");
        fs::write(&path, &source).unwrap();
        migrate(dir.path(), "CI104", 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
    let source = format!(
        "jobs:\n  test:\n{CALL}\n    with: &shared\n      sessions: tests\n  other:\n    uses: other/repo/.github/workflows/test.yml@v1\n    with: *shared\n"
    );
    fs::write(&path, &source).unwrap();
    migrate(dir.path(), "CI104", 1);
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn explicit_nulls_require_lists_instead_of_default_sessions() {
    let dir = project("invalid(");
    let path = dir.path().join(PATH);
    let source =
        format!("jobs:\n  test:\n{CALL}\n    with:\n      sessions: null\n      draft-sessions:\n");
    fs::write(&path, &source).unwrap();
    let report: serde_json::Value =
        serde_json::from_str(&migrate(dir.path(), "CI104,CI105", 1)).unwrap();
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 2);
    assert!(
        found
            .iter()
            .all(|d| d["code"] == "CI104" && d["replacement"].is_null())
    );
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn checks_defaults_overrides_and_aliased_registrations_from_either_input() {
    let dir = project(
        "from nox import session as task\n@task(python=['3.14'])\ndef tests(s): pass\n@task(name='run-model')\ndef run(s): pass\n",
    );
    let path = dir.path().join(PATH);
    let source = format!("jobs:\n  test:\n{CALL}\n");
    fs::write(&path, &source).unwrap();
    let run = |file: &str, status| {
        check(
            dir.path(),
            &["--select", "CI105", "--strict", "--json", file],
            status,
        )
    };
    let result = run(PATH, 1);
    assert_eq!(result, run("noxfile.py", 1));
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
    assert!(result.contains("minimums"));
    fs::write(
        &path,
        format!("{source}    with:\n      sessions: '[\"run-model(x=1)\",\"tests-3.14\"]'\n"),
    )
    .unwrap();
    run(".", 0);
    fs::write(
        dir.path().join("noxfile.py"),
        "@nox.session(name=name)\ndef run(s): pass",
    )
    .unwrap();
    run(".", 2);
}

#[test]
fn checks_reachable_matrix_choices_and_skips_unresolved_expressions() {
    let dir = project("@nox.session(python='3.14')\ndef tests(s): pass");
    let path = dir.path().join(PATH);
    for (matrix, expr, status) in [
        (
            "include: [{list: '[\"tests\"]'}, {list: '[\"other\"]'}]",
            "matrix.list",
            1,
        ),
        (
            "include: [{list: '[\"tests\"]'}, {list: '[\"tests\"]'}]",
            "matrix.list",
            0,
        ),
        ("list: ['[]']", "matrix.list", 1),
        (
            "os: [linux]",
            "matrix.os == 'LINUX' && '[\"tests\"]' || '[\"other\"]'",
            0,
        ),
        (
            "os: [linux, windows]",
            "matrix.os == 'linux' && '[\"tests\"]' || '[\"other\"]'",
            1,
        ),
        ("os: [linux]", "inputs.names", 2),
        ("os: [linux], exclude: [{os: linux}]", "matrix.os", 2),
    ] {
        let expression = format!("${{{{ {expr} }}}}");
        let source = format!(
            "jobs:\n  test:\n{CALL}\n    strategy:\n      matrix:\n        {{{matrix}}}\n    with:\n      sessions: {expression}\n"
        );
        fs::write(&path, &source).unwrap();
        migrate(dir.path(), "CI104,CI105", status);
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
}

#[test]
fn versioned_requests_follow_only_static_session_matrices() {
    let source = "PY = ['3.11', '3.12']
@nox.session(python=PY)
def tests(s): pass
@nox.session(python=PY)
def minimums(s): pass
";
    let dir = project(source);
    let root = dir.path();
    let workflow = format!(
        "jobs:\n  test:\n{CALL}\n    with:\n      sessions: '[\"tests-3.12\"]'\n      draft-sessions: '[\"minimums-3.10\"]'\n"
    );
    fs::write(root.join(PATH), workflow).unwrap();
    let args = ["--select", "CI105", "--strict", "--json"];
    assert!(check(root, &args, 1).contains("minimums-3.10"));
    for valid in [
        source.replace("'3.11'", "'3.10'"),
        source.replace("['3.11', '3.12']", "nox.project.python_versions(project)"),
        format!("{source}@nox.session(name='minimums-3.10')\ndef explicit(s): pass\n"),
        format!("PY = versions()\n{source}"),
    ] {
        fs::write(root.join("noxfile.py"), valid).unwrap();
        check(root, &args, 0);
    }
}

#[test]
fn interpreter_names_match_nox_verbatim() {
    let dir = project(
        "@nox.session(python=['3.13', # stable
                     '3.14t'])
def tests(s): pass
@nox.session(python='pypy3.13')
def lint(s): pass
@nox.session(name='run-model', python=['cpython-3.14'])
def model(s): pass
@nox.session
def regular(s): pass
@nox.session(python=[])
def empty(s): pass
",
    );
    let root = dir.path();
    let source = format!(
        r#"jobs:
  test:
{CALL}
    with:
      sessions: '["tests-3.13","tests-3.14t","lint-pypy3.13","run-model-cpython-3.14","regular"]'
      draft-sessions: '["tests-3.14","tests-3.13t","lint-3.13","regular-3.14","empty"]'
"#
    );
    fs::write(root.join(PATH), source).unwrap();
    let result = check(root, &["--select", "CI105", "--strict", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 5);
    assert!(
        found
            .iter()
            .all(|d| d["message"].as_str().unwrap().contains("draft-sessions"))
    );
}
