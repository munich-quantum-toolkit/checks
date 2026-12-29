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
fn workflow_selectors_use_root_shell_commands_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = ".github/workflows/test.yml";
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let source = r#"jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - run: uv sync --extra=build
      - run: |
          uv venv
          uv pip install --python .venv/bin/python --group BUILD dist/*.whl
          uv run --group test python -m demo --group child
      - run: >-
          uv run --locked --python 3.13 --no-dev --group TEST
          python -m pytest
      - run: "uv export --only-group=tset"
      - run: uv sync --group elsewhere
        working-directory: subdir
      - run: |
          cd other
          uv run --group other pytest
      - run: echo "uv sync --group text"
  other:
    defaults:
      run:
        working-directory: other
    steps:
      - run: uv sync --group other
"#
    .replace('\n', "\r\n");
    fs::write(root.join(path), &source).unwrap();
    fs::write(
        root.join("pyproject.toml"),
        "[project]\nname='demo'\n[dependency-groups]\nbuild=[]\ntest=[]\n",
    )
    .unwrap();
    let args = [
        "--select",
        "CI116",
        "--strict",
        "--fix",
        "--allow-migration",
        "CI116",
    ];
    let result = check_json(root, &[&args[..3], &["pyproject.toml"]].concat(), 1);
    let lines: Vec<_> = result["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["primary"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, [5, 8, 11, 13]);
    let remaining = check_json(root, &[&args[..], &[path]].concat(), 1);
    assert_eq!(remaining["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(
        fs::read_to_string(root.join(path)).unwrap(),
        source
            .replace("--extra=build", "--group=build")
            .replace("--group BUILD", "--group build")
            .replace("--group TEST", "--group test")
    );
    fs::write(
        root.join(path),
        format!("defaults:\n  run:\n    working-directory: other\n{source}"),
    )
    .unwrap();
    check_json(root, &args, 0);
}

#[test]
fn ci101_requires_a_runnable_ty_hook() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = ".github/workflows/lint.yml";
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    fs::write(root.join(path), "jobs:\n  lint:\n    uses: munich-quantum-toolkit/workflows/.github/workflows/reusable-python-linter.yml@v3.1.2\n").unwrap();
    let hooks = ".pre-commit-config.yaml";
    let config = "default_stages: [pre-push]
repos:
  - repo: https://github.com/astral-sh/ty-pre-commit
    rev: v1.5.0
    hooks: [{id: ty}]
  - repo: local
    hooks: [{id: types, alias: ty, stages: [commit-msg]}]
";
    fs::write(root.join(hooks), config).unwrap();
    let result = check(root, &["--select", "CI101", "--json", hooks], 1);
    let json = parse_json(&result);
    assert_eq!(json["diagnostics"][0]["related"]["line"], 5);
    assert!(result.contains("manual stage"));
    for stage in ["manual", "pre-commit", "commit"] {
        fs::write(root.join(hooks), config.replace("commit-msg", stage)).unwrap();
        check(root, &["--select", "CI101", path], 0);
    }
    fs::write(
        root.join(hooks),
        config.replace("astral-sh/ty-pre-commit", "example/other"),
    )
    .unwrap();
    check(root, &["--select", "CI101", hooks], 0);
}

#[test]
fn ci101_checks_both_sides_of_the_workflow_contract() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = ".github/workflows/lint.yaml";
    let hooks = ".pre-commit-config.yaml";
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let uses = "munich-quantum-toolkit/workflows/.github/workflows/reusable-python-linter.yml@13350d1839a72acdcc87c1b12a9239faf5899b5d";
    let source = format!(
        "name: π
jobs:
  lint:
    uses: {uses}
  again: {{uses: '{uses}', with: {{enable-ty: true}}}}
  off: {{uses: {uses}, with: {{enable-ty: false}}}}
"
    )
    .replace('\n', "\r\n");
    fs::write(root.join(path), &source).unwrap();
    let missing = "ci: {skip: [ty]}\nrepos: [{repo: local, hooks: [{id: typos}]}]\n";
    fs::write(root.join(hooks), missing).unwrap();
    check(root, &[], 1);
    let from_hooks = check(root, &["--select", "CI101", "--json", hooks], 1);
    let from_job = check(root, &["--select", "CI101", "--json", path, path], 1);
    assert_eq!(from_hooks, from_job);
    let report = parse_json(&from_job);
    let diagnostics = report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 2);
    for (i, finding) in diagnostics.iter().enumerate() {
        let span = &finding["primary"];
        assert_eq!(span["path"], path);
        assert_eq!(span["line"], i + 4);
        let offset = source.match_indices(uses).nth(i).unwrap().0;
        assert_eq!(span["bytes"]["start"], offset);
        assert_eq!(span["bytes"]["end"], offset + uses.len());
        assert!(finding["replacement"].is_null());
    }
    fs::write(
        root.join(hooks),
        missing.replace("id: typos", "id: types, alias: ty"),
    )
    .unwrap();
    check(root, &["--select", "CI101", "--strict"], 0);
    let filtered =
        "[[repos]]\nrepo='local'\n[[repos.hooks]]\nid='types'\nalias='ty'\nstages=['pre-push']";
    fs::write(root.join("prek.toml"), filtered).unwrap();
    let report = check_json(root, &["--select", "CI101", "prek.toml"], 1);
    let diagnostics = report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 2);
    for issue in diagnostics {
        assert_eq!(issue["related"]["path"], "prek.toml");
        assert_eq!(issue["related"]["line"], 4);
        assert_eq!(issue["related"]["column"], 5);
    }
    fs::write(root.join("prek.toml"), "repos = []").unwrap();
    check(root, &["--select", "CI101", "prek.toml"], 1);
    fs::remove_file(root.join("prek.toml")).unwrap();
    fs::remove_file(root.join(hooks)).unwrap();
    check(root, &["--select", "CI101", hooks], 1);
    fs::write(
        root.join("pyproject.toml"),
        "[tool.prek]\nrepos = [{hooks = [{id = 'ty'}]}]",
    )
    .unwrap();
    check(root, &["--select", "CI", "pyproject.toml"], 0);
}

#[test]
fn ci101_distinguishes_skips_from_disabled_and_unrelated_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let path = ".github/workflows/ci.yml";
    let uses = "munich-quantum-toolkit/workflows/.github/workflows/reusable-python-linter.yml";
    let source = format!(
        r#"
jobs:
  active:
    uses: {uses}@v3.1.1
  dynamic:
    uses: {uses}@v3.1.0
    with:
      enable-ty: ${{{{ inputs.check-types }}}}
  unknown:
    uses: {uses}@unverified # v3.1.2
  bare:
    uses: {uses}@13350d1839a72acdcc87c1b12a9239faf5899b5d
    # v3.1.2
  disabled:
    uses: {uses}@v3.1.2
    with:
      enable-ty: false
  other:
    steps:
      - run: |
          echo "uses: {uses}@v3.1.2"
"#
    );
    fs::write(root.join(path), source).unwrap();
    fs::write(
        root.join(".pre-commit-config.yml"),
        "ci: {skip: [ty]}\nrepos: [{hooks: [{id: ty}]}]",
    )
    .unwrap();
    let report = check_json(root, &["--select", "CI101", "--strict"], 2);
    assert_eq!(report["skipped"].as_array().unwrap().len(), 1);
    assert_eq!(report["diagnostics"], serde_json::json!([]));
    fs::write(
        root.join("mqt-checks.toml"),
        r#"
select = ["ALL"]
[per-file-ignores]
".github/workflows/ci.yml" = ["CI101"]
".pre-commit-config.yml" = ["PREK"]
"#,
    )
    .unwrap();
    fs::write(root.join("renovate.json"), "{}").unwrap();
    fs::write(root.join(".pre-commit-config.yml"), "invalid: [").unwrap();
    check(root, &["--strict", ".pre-commit-config.yml"], 0);
}

#[test]
fn ci102_checks_reusable_workflows_independently_of_the_ty_hook() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let path = ".github/workflows/lint.yml";
    let prefix = "munich-quantum-toolkit/workflows/.github/workflows";
    let source = format!(
        "jobs:
  lint:
    uses: {prefix}/reusable-python-linter.yml@v3.0.0
  docs:
    uses: '{prefix}/reusable-docs.yml@ffe0f2765a034310f50e3e17715e744daf9789b1' # v3.0.0
  latest:
    uses: {prefix}/reusable-docs.yml@v3.10.0
  minimum:
    uses: {prefix}/reusable-docs.yml@v3.1.2
  fork:
    uses: elsewhere/workflows/.github/workflows/reusable-docs.yml@v2.0.0
  local:
    steps:
      - run: echo {prefix}/reusable-docs.yml@v3.0.0
"
    )
    .replace('\n', "\r\n");
    fs::write(root.join(path), &source).unwrap();
    fs::write(root.join("prek.toml"), "repos = []").unwrap();
    let report = check_json(root, &["--select", "CI102", "--strict"], 1);
    assert_eq!(report["inputs"], serde_json::json!([path]));
    let findings = report["diagnostics"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0]["primary"]["line"], 3);
    assert_eq!(findings[1]["primary"]["line"], 5);
    assert!(findings.iter().all(|d| d["replacement"].is_string()));
    check(root, &["--select", "CI102", "prek.toml"], 0);
    check(root, &["--select", "CI101", "prek.toml"], 1);
    let report = check_json(root, &["--select", "CI", "prek.toml", path], 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 3);

    check(root, &["--select", "CI102", "--fix"], 1);
    assert_eq!(fs::read_to_string(root.join(path)).unwrap(), source);
    check(
        root,
        &["--select", "CI102", "--fix", "--allow-migration", "CI102"],
        0,
    );
    let pin = "13350d1839a72acdcc87c1b12a9239faf5899b5d";
    assert_eq!(
        fs::read_to_string(root.join(path)).unwrap(),
        source
            .replacen("@v3.0.0", &format!("@{pin} # v3.1.2"), 1)
            .replace(
                "ffe0f2765a034310f50e3e17715e744daf9789b1' # v3.0.0",
                &format!("{pin}' # v3.1.2")
            )
    );
}

#[test]
fn ci102_checks_action_steps_and_reports_unverifiable_revisions_without_strict() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let path = ".github/workflows/ci.yml";
    let action = "munich-quantum-toolkit/workflows/.github/actions/build-sdist";
    let old = "e83939ee416074b48eccb2022767de812c701465";
    let pin = "13350d1839a72acdcc87c1b12a9239faf5899b5d";
    let source = format!(
        r#"jobs:
  package:
    steps:
      - uses: "{action}@{old}" # v3.1.1
      - uses: {action}@main
      - uses: {action}@{old}
      - uses: {action}@{old} # v3.1.2
      - uses: {action}@v3.1.0 # keep this note
      - uses: {action}@{pin} # v3.1.2
      - uses: {action}@1111111111111111111111111111111111111111 # v4.0.0
"#
    );
    fs::write(root.join(path), &source).unwrap();
    let report = check_json(root, &["--select", "CI102"], 1);
    assert_eq!(report["skipped"], serde_json::json!([]));
    let findings = report["diagnostics"].as_array().unwrap();
    assert_eq!(findings.len(), 5);
    assert!(findings[1..].iter().all(|f| f["replacement"].is_null()));
    check(
        root,
        &["--select", "CI102", "--fix", "--allow-migration", "CI102"],
        1,
    );
    assert_eq!(
        fs::read_to_string(root.join(path)).unwrap(),
        source.replacen(
            &format!("{old}\" # v3.1.1"),
            &format!("{pin}\" # v3.1.2"),
            1
        )
    );
}

#[test]
fn ci103_tracks_stubs_session_declarations_without_running_python() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let workflow = ".github/workflows/stubs.yaml";
    let nox = root.join("noxfile.py");
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let uses =
        "munich-quantum-toolkit/workflows/.github/workflows/reusable-python-linter.yml@v3.1.2";
    fs::write(
        root.join(workflow),
        format!(
            "jobs:
  lint:
    uses: {uses}
    with: {{check-stubs: true}}
  off: {{uses: {uses}, with: {{check-stubs: false}}}}
  default: {{uses: {uses}}}
  other: {{uses: other/repo/.github/workflows/lint.yml@main, with: {{check-stubs: true}}}}
"
        ),
    )
    .unwrap();
    let report = check_json(root, &["--select", "CI103", "noxfile.py"], 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(report["diagnostics"][0]["primary"]["line"], 3);
    for (source, status) in [
        ("import nox\n@nox.session\ndef stubs(s): pass", 0),
        (
            "import nox\n@nox.session(default=False, python=['3.13','3.14'])\ndef stubs(s): pass",
            0,
        ),
        ("from nox import *\n@session()\ndef stubs(s): pass", 2),
        (
            "import nox as nx\n@nx.session(name='stubs')\ndef generate(s): pass",
            0,
        ),
        (
            "from nox import session as task\n@task()\ndef stubs(s): pass",
            0,
        ),
        (
            "from nox import session\n@session(name='other')\ndef stubs(s): pass",
            1,
        ),
        ("# @nox.session\ndef stubs(s): pass", 1),
        ("@other.session\ndef stubs(s): pass", 1),
        (
            "import nox\n@nox.session(name=name)\ndef generate(s): pass",
            2,
        ),
        ("import nox\n@nox.session(**kw)\ndef generate(s): pass", 2),
        (
            "import nox\nif enabled:\n @nox.session\n def stubs(s): pass",
            2,
        ),
        ("import nox\nnox.session(name='stubs')(generate)", 2),
    ] {
        fs::write(
            &nox,
            format!("raise RuntimeError('never execute')\n{source}\n"),
        )
        .unwrap();
        let by_nox = check(
            root,
            &["--select", "CI103", "--json", "--strict", "./noxfile.py"],
            status,
        );
        let by_job = check(
            root,
            &["--select", "CI103", "--json", "--strict", workflow],
            status,
        );
        assert_eq!(by_nox, by_job);
    }
    fs::write(nox, "bad(").unwrap();
    let dynamic = "${{ inputs.generate }}";
    fs::write(
        root.join(workflow),
        format!("jobs:\n  lint:\n    uses: {uses}\n    with:\n      check-stubs: {dynamic}\n"),
    )
    .unwrap();
    let result = check(root, &["--select", "CI103", "--strict", "--json"], 2);
    assert!(result.contains("dynamic check-stubs"));
    check(root, &["--select", "CI102", "--strict"], 0);
}

#[test]
fn ci115_inherits_cpp_defaults_and_keeps_project_choices() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let path = root.join(".github/workflows/ci.yml");
    let cpp = "munich-quantum-toolkit/workflows/.github/workflows/reusable-cpp-";
    let source = format!(
        r#"jobs:
  lint:
    uses: {cpp}linter.yml@v3.1.2
    with:
      clang-version: 23
      build-project: true
      files-changed-only: true
      cpp-linter-extra-args: "-std=c++20 -Wunused-template"
  test:
    uses: {cpp}tests-ubuntu.yml@v3.1.2
    with:
      runs-on: ubuntu-26.04
      preset-name: ubuntu
      run-on-draft: false
  package:
    uses: {cpp}packaging.yml@v3.1.2
    with:
      runs-on: 'ubuntu-26.04'
    secrets: inherit
  other:
    uses: other/workflows/.github/workflows/reusable-cpp-linter.yml@v3.1.2
    with:
      clang-version: 23
"#
    )
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let args = ["--select", "CI115", "--fix"];
    let result = check_json(root, &args[..2], 1);
    assert_eq!(result["diagnostics"].as_array().unwrap().len(), 4);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source
            .replacen("      clang-version: 23\r\n", "", 1)
            .replace("      files-changed-only: true\r\n", "")
            .replace("      runs-on: ubuntu-26.04\r\n", "")
            .replace("    with:\r\n      runs-on: 'ubuntu-26.04'\r\n", "")
    );
}

#[test]
fn ci115_keeps_commented_inline_and_aliased_inputs_for_review() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let path = root.join(".github/workflows/ci.yml");
    let lint = "munich-quantum-toolkit/workflows/.github/workflows/reusable-cpp-linter.yml@v3.1.2";
    for version in ["v2.0.0", "main", "v4.0.0"] {
        let other = lint.replace("v3.1.2", version);
        let text =
            format!("jobs:\n  cpp:\n    uses: {other}\n    with:\n      clang-version: 23\n");
        fs::write(&path, &text).unwrap();
        check(root, &["--select", "CI115", "--fix"], 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
    for entries in [
        "\n      files-changed-only: true # keep",
        " {clang-version: 23}",
        "\n      build-project: &shared false",
    ] {
        let text = format!("jobs:\n  cpp:\n    uses: {lint}\n    with:{entries}\n");
        fs::write(&path, &text).unwrap();
        check(root, &["--select", "CI115", "--fix"], 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
}

#[test]
fn required_artifact_uploads_fail_when_the_path_matches_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let workflows = root.join(".github/workflows");
    fs::create_dir_all(&workflows).unwrap();
    let path = workflows.join("uploads.yml");
    let source = r#"jobs:
  build:
    steps:
      - uses: actions/upload-artifact@v7
        with:
          name: wheel
          path: |
            dist/*.whl
            dist/*.tar.gz
      - uses: actions/upload-artifact@v7
        with: {path: website, IF-NO-FILES-FOUND: 'warn'} # preview
      - uses: actions/upload-artifact@v7
        if: failure()
        with:
          path: logs/
      - uses: actions/download-artifact@v8
        with:
          path: wheelhouse/
"#
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let args = ["--select", "CI117", "--fix", "--allow-migration", "CI117"];
    let result = check_json(root, &args[..3], 1);
    assert_eq!(result["diagnostics"].as_array().unwrap().len(), 2);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source
            .replacen("path:", "if-no-files-found: error\r\n          path:", 1)
            .replace("'warn'", "'error'")
    );
    fs::write(&path, source.replace("name: wheel", "name: &label wheel")).unwrap();
    let report = check_json(root, &args, 1);
    assert!(report["changed"].as_array().unwrap().is_empty());
}
