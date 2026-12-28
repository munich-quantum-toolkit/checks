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

use std::{fs, path::Path, process::Command};

mod bind;
mod cmake;
mod core;
mod cpp;
mod docs;
mod docs_workflows;
mod filters;
mod gates;
mod mlir;
mod notes;
mod nox;
mod prek;
mod presets;
mod qdmi;
mod release;
mod review;
mod sessions;
mod vendor;

fn check(root: &Path, args: &[&str], status: i32) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_mqt-checks"))
        .current_dir(root)
        .arg("check")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(status), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn selection_precedes_input_reads() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("note.md"), "No citations.").unwrap();
    fs::write(dir.path().join("noxfile.py"), "mqt.nox.tests(").unwrap();
    fs::write(dir.path().join("pyproject.toml"), "bad toml").unwrap();
    check(
        dir.path(),
        &[
            "--select",
            "DOC102",
            "--isolated",
            "note.md",
            "noxfile.py",
            "missing.txt",
        ],
        0,
    );
    check(dir.path(), &["--select", "NOX101", "noxfile.py"], 2);
    check(dir.path(), &["--select", "DOCC102", "note.md"], 2);
}

#[test]
fn migration_approval_requires_a_write() {
    let dir = tempfile::tempdir().unwrap();
    for option in ["--diff", "--show-plan"] {
        check(
            dir.path(),
            &["--select", "DOC102", option, "--allow-migration", "DOC102"],
            2,
        );
    }
}

#[test]
fn a_read_only_destination_prevents_the_entire_batch() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let first = root.join("a.md");
    let last = root.join("b.md");
    let source = "[a](https://arxiv.org/pdf/2311.03454)";
    fs::write(&first, source).unwrap();
    fs::write(&last, source).unwrap();
    let original = fs::metadata(&last).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&last, readonly).unwrap();
    let patch = check(root, &["--select", "DOC102", "--diff"], 1);
    assert!(patch.contains("a.md") && patch.contains("b.md"));
    let fix = ["--select", "DOC102", "--fix", "--allow-migration", "DOC102"];
    check(root, &fix, 2);
    fs::set_permissions(&last, original).unwrap();
    assert_eq!(fs::read_to_string(&first).unwrap(), source);
    assert_eq!(fs::read_to_string(&last).unwrap(), source);
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    check(root, &fix, 0);
    for file in [first, last] {
        assert_eq!(
            fs::read_to_string(file).unwrap(),
            source.replace("pdf", "abs")
        );
    }
}

#[cfg(unix)]
#[test]
fn refuses_symlink_writes() {
    let dir = tempfile::tempdir().unwrap();
    let source = "[a](https://arxiv.org/pdf/2311.03454)";
    let path = dir.path().join("target");
    fs::write(&path, source).unwrap();
    std::os::unix::fs::symlink(&path, dir.path().join("link.md")).unwrap();
    check(
        dir.path(),
        &[
            "--select",
            "DOC102",
            "--fix",
            "--allow-migration",
            "DOC102",
            "link.md",
        ],
        2,
    );
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn config_and_selection_apply_to_discovery_and_explicit_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let config = r#"
select=["DOC"]
exclude=["ignored/**"]
[severity]
DOC102="warning"
[per-file-ignores]
"skip.md"=["DOC"]
"#;
    fs::create_dir(root.join("ignored")).unwrap();
    for file in ["note.md", "skip.md", "ignored/b.md"] {
        fs::write(root.join(file), "[a](https://arxiv.org/pdf/2311.03454)").unwrap();
    }
    fs::write(root.join("mqt-checks.toml"), config).unwrap();
    let all = check(root, &["--json"], 0);
    assert_eq!(all, check(root, &["--json", "mqt-checks.toml"], 0));
    let explicit = check(
        root,
        &[
            "--output-format",
            "json",
            "ignored/b.md",
            "note.md",
            "skip.md",
        ],
        0,
    );
    assert_eq!(all, explicit);
    let report: serde_json::Value = serde_json::from_str(&all).unwrap();
    assert_eq!(report["inputs"], serde_json::json!(["note.md"]));
    assert_eq!(report["diagnostics"][0]["severity"], "warning");
    fs::write(
        root.join("pyproject.toml"),
        format!(
            "[tool.mqt-checks]\n{}",
            config.replace("\n[", "\n[tool.mqt-checks.")
        ),
    )
    .unwrap();
    check(root, &[], 2);
    fs::remove_file(root.join("mqt-checks.toml")).unwrap();
    let pyproject = check(root, &["--json"], 0);
    assert_eq!(all, pyproject);
}

#[test]
fn strict_skips_prevent_writes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let note = "[a](https://arxiv.org/pdf/2311.03454)";
    fs::write(root.join("note.md"), note).unwrap();
    fs::write(
        root.join("noxfile.py"),
        "mqt.nox.tests(session, groups=names)",
    )
    .unwrap();
    check(
        root,
        &[
            "--strict",
            "--select",
            "DOC,NOX",
            "--fix",
            "--allow-migration",
            "DOC102",
        ],
        2,
    );
    assert_eq!(fs::read_to_string(root.join("note.md")).unwrap(), note);
}

#[test]
fn all_selects_the_catalog_and_respects_exceptions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let all: serde_json::Value =
        serde_json::from_str(&check(root, &["--select", "ALL", "--show-plan"], 0)).unwrap();
    let codes: Vec<_> = mqt_checks::rules::RULES.iter().map(|r| r.code).collect();
    assert_eq!(all["selected"], serde_json::json!(codes));

    fs::write(
        root.join("pyproject.toml"),
        r#"
[tool.mqt-checks]
select = ["ALL"]
ignore = ["NOX", "BIND", "PREK"]

[tool.mqt-checks.per-file-ignores]
"skip.md" = ["DOC"]
"#,
    )
    .unwrap();
    fs::write(root.join("noxfile.py"), "mqt.nox.tests(").unwrap();
    for file in ["note.md", "skip.md"] {
        fs::write(root.join(file), "[a](https://arxiv.org/pdf/2311.03454)").unwrap();
    }
    let report: serde_json::Value = serde_json::from_str(&check(root, &["--json"], 1)).unwrap();
    assert_eq!(
        report["inputs"],
        serde_json::json!(["note.md", "pyproject.toml"])
    );
    assert_eq!(report["diagnostics"][0]["code"], "DOC102");
    check(root, &["--select", "NOX"], 0);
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
    let json: serde_json::Value = serde_json::from_str(&result).unwrap();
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
    check(root, &[], 0);
    let from_hooks = check(root, &["--select", "CI101", "--json", hooks], 1);
    let from_job = check(root, &["--select", "CI101", "--json", path, path], 1);
    assert_eq!(from_hooks, from_job);
    let report: serde_json::Value = serde_json::from_str(&from_job).unwrap();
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
    let result = check(root, &["--select", "ALL", "--strict", "--json"], 2);
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(report["skipped"].as_array().unwrap().len(), 3);
    assert_eq!(report["diagnostics"], serde_json::json!([]));
    fs::write(
        root.join("mqt-checks.toml"),
        r#"
select = ["ALL"]
[per-file-ignores]
".github/workflows/ci.yml" = ["CI101"]
"#,
    )
    .unwrap();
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
    uses: {prefix}/reusable-docs.yml@v3.1.0
  fork:
    uses: elsewhere/workflows/.github/workflows/reusable-docs.yml@v2.0.0
  local:
    steps:
      - run: echo {prefix}/reusable-docs.yml@v3.0.0
"
    )
    .replace('\n', "\r\n");
    fs::write(root.join(path), source).unwrap();
    fs::write(root.join("prek.toml"), "repos = []").unwrap();
    let result = check(root, &["--select", "CI102", "--strict", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(report["inputs"], serde_json::json!([path]));
    let findings = report["diagnostics"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0]["primary"]["line"], 3);
    assert_eq!(findings[1]["primary"]["line"], 5);
    assert!(findings.iter().all(|d| d["replacement"].is_null()));
    check(root, &["--select", "CI102", "prek.toml"], 0);
    check(root, &["--select", "CI101", "prek.toml"], 1);
    let result = check(root, &["--select", "CI", "--json", "prek.toml", path], 1);
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 3);
}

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
    let before = check(root, &["--select", "PKG", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&before).unwrap();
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
    let report: serde_json::Value = serde_json::from_str(&after).unwrap();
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
    let args = ["--select", "PKG101,PKG102", "--json", "--fix"];
    let result = check(dir.path(), &args, 1);
    let parsed: serde_json::Value = serde_json::from_str(&result).unwrap();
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
    let args = [
        "--select",
        "PKG107",
        "--json",
        "--fix",
        "--allow-migration",
        "PKG107",
    ];
    let result = check(dir.path(), &args, 1);
    let parsed: serde_json::Value = serde_json::from_str(&result).unwrap();
    let issues = parsed["diagnostics"].as_array().unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0]["related"]["line"], 2);
    assert!(issues[0]["replacement"].is_null());
    let expected=source.replace("    'Programming Language :: Python :: 3.9',\r\n    'Programming Language :: Python :: 3.10',\r\n","");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    let unsupported = source.replace("3.11.5", "3.12");
    fs::write(&path, &unsupported).unwrap();
    check(dir.path(), &args, 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), unsupported);
    fs::write(&path, source.replace("3.11.5", "3.11.5,<4")).unwrap();
    check(dir.path(), &args, 0);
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
    let result = check(dir.path(), &["--select", "PKG106", "--fix", "--json"], 1);
    let parsed: serde_json::Value = serde_json::from_str(&result).unwrap();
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
    let result = check(dir.path(), &["--select", "PKG103,PKG105", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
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
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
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
    check(dir.path(), &["--select", "ALL"], 0);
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
    let result = check(root, &["--select", "CI103", "--json", "noxfile.py"], 1);
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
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
fn only_a_generated_patch_replaces_migration_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = r#"/** @brief A documented operation.
 * Keep this text.
 */
void build(mlir::Value input) {
    const mlir::Value local = input;
}
"#;
    fs::write(root.join("op.cpp"), source).unwrap();
    fs::write(
        root.join("README.md"),
        "Intro\r\n📎 [paper](https://arxiv.org/pdf/2311.03454)\r\n",
    )
    .unwrap();
    fs::create_dir(root.join("cmake")).unwrap();
    let dependencies = r#"set(DEP_MINIMUM_VERSION 2.0)
set(DEP_REV main)
FetchContent_Declare(dep GIT_TAG ${DEP_REV})
"#;
    fs::write(root.join("cmake/ExternalDependencies.cmake"), dependencies).unwrap();
    let mut cli = Command::new(env!("CARGO_BIN_EXE_mqt-checks"));
    cli.current_dir(root).args([
        "check",
        "--select",
        "DOC102,MLIR102,CPP106,CMAKE101",
        "--diff",
    ]);
    let preview = cli.output().unwrap();
    assert_eq!(preview.status.code(), Some(1));
    assert!(!preview.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&preview.stderr).contains("error["));
    let strict = cli.arg("--strict").output().unwrap();
    assert_eq!(strict.status.code(), Some(2));
    assert!(strict.stdout.is_empty());
    let text = String::from_utf8(strict.stderr).unwrap();
    assert!(text.contains("README.md:2:11"));
    assert!(text.contains("op.cpp:5:5"));
    assert!(text.contains("Replace with https://arxiv.org/abs/2311.03454"));
    assert!(text.contains("Remove the highlighted text with --fix --allow-migration MLIR102"));
    assert!(text.contains("Preview with --diff and apply with --fix --allow-migration CPP106"));
    assert_eq!(text.matches("Keep this text.").count(), 1);
    assert!(text.contains("No edits produced"));
    assert_eq!(fs::read_to_string(root.join("op.cpp")).unwrap(), source);
}

#[test]
fn closed_output_pipes_preserve_the_command_status() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("paper.md"),
        "[a](https://arxiv.org/pdf/2311.03454)",
    )
    .unwrap();
    for (args, code) in [
        (vec!["rule", "--all"], 0),
        (vec!["schema", "config"], 0),
        (vec!["check", "--select", "DOC102", "--json"], 1),
        (vec!["check", "--select", "DOC102", "--diff"], 1),
    ] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let output = Command::new(env!("CARGO_BIN_EXE_mqt-checks"))
            .current_dir(dir.path())
            .args(&args)
            .stdout(writer)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
    }
}

#[test]
fn statistics_count_only_available_edits_and_follow_the_recheck() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("mqt-checks.toml"),
        r#"select=["CPP102","CPP106","DOC102"]
[severity]
CPP106="warning""#,
    )
    .unwrap();
    fs::write(
        root.join("demo.hpp"),
        concat!(
            "/** @brief Value. */\nint value;\n",
            "/** @brief Neighbors. */\n/// Details.\nint other;\n",
            "// NOLINT (misc-include-cleaner)\n"
        ),
    )
    .unwrap();
    fs::write(
        root.join("demo.md"),
        "[paper](https://arxiv.org/pdf/2311.03454)",
    )
    .unwrap();

    let rows = |text: String| {
        text.lines()
            .skip(1)
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
    };
    let summary = rows(check(root, &["--statistics"], 1));
    assert_eq!(
        summary,
        [
            "CPP106 0 2 0 1 block-doc-comment",
            "CPP102 1 0 1 0 spaced-nolint",
            "DOC102 1 0 0 1 arxiv-abstract",
        ]
    );
    let after = check(
        root,
        &["--statistics", "--fix", "--allow-migration", "DOC102"],
        0,
    );
    assert_eq!(rows(after), summary[..1]);
    for option in ["--json", "--show-plan", "--diff"] {
        check(root, &["--statistics", option], 2);
    }
}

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
    let result = check(
        root,
        &[
            "--select",
            "LINT",
            "--json",
            "--strict",
            "--fix",
            "pyproject.toml",
        ],
        0,
    );
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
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
    let report: serde_json::Value =
        serde_json::from_str(&check(dir.path(), &["--select", "LINT101", "--json"], 0)).unwrap();
    assert_eq!(report["diagnostics"][0]["code"], "LINT101");
    assert!(report["diagnostics"][0]["replacement"].is_null());
}

#[test]
fn nested_directory_checks_respect_parent_ignores_and_explicit_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join(".git")).unwrap();
    fs::create_dir_all(root.join("docs/api")).unwrap();
    fs::write(root.join(".gitignore"), "docs/api/\n*.draft.md\n").unwrap();
    let example = "`uv add demo[qt]`\n";
    for path in ["docs/api/index.md", "docs/note.draft.md", "docs/readme.md"] {
        fs::write(root.join(path), example).unwrap();
    }
    let inputs = |paths: &[&str]| {
        let args = [&["--select", "DOC103", "--show-plan"][..], paths].concat();
        let report: serde_json::Value = serde_json::from_str(&check(root, &args, 0)).unwrap();
        report["inputs"].clone()
    };
    for paths in [&["."][..], &["docs"], &["docs", "docs/api", "."]] {
        assert_eq!(inputs(paths), serde_json::json!(["docs/readme.md"]));
    }
    assert_eq!(inputs(&["docs/api"]), serde_json::json!([]));
    let ignored = "docs/api/index.md";
    assert_eq!(inputs(&[ignored]), serde_json::json!([ignored]));
    check(root, &["--select", "DOC103", "--fix", "docs"], 0);
    assert_eq!(fs::read_to_string(root.join(ignored)).unwrap(), example);
    assert_eq!(
        fs::read_to_string(root.join("docs/readme.md")).unwrap(),
        "`uv add \"demo[qt]\"`\n"
    );
}
