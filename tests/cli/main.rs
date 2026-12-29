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

use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

mod bind;
mod ci;
mod cmake;
mod core;
mod cpp;
mod docs;
mod docs_workflows;
mod filters;
mod gates;
mod lint;
mod mlir;
mod notes;
mod nox;
mod package;
mod prek;
mod presets;
mod qdmi;
mod release;
mod review;
mod sessions;
mod vendor;

fn project_with_hooks() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("renovate.json"), "{}").unwrap();
    fs::write(
        root.join(".rumdl.toml"),
        "[MD052]\nshortcut-syntax = true\n",
    )
    .unwrap();
    fs::write(
        root.join("prek.toml"),
        r#"minimum_prek_version="0.6.0"
repos=[
            {repo="local",hooks=[{id="rumdl"}]},
            {repo="https://github.com/henryiii/validate-pyproject-schema-store",hooks=[{id="validate-pyproject"}]}
        ]"#,
    )
    .unwrap();
    dir
}

#[track_caller]
fn run_check(root: &Path, args: &[&str], status: i32) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_mqt-checks"))
        .current_dir(root)
        .arg("check")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(status),
        "check {args:?}: {output:?}"
    );
    output
}

#[track_caller]
fn check(root: &Path, args: &[&str], status: i32) -> String {
    String::from_utf8(run_check(root, args, status).stdout).unwrap()
}

#[track_caller]
fn check_error(root: &Path, args: &[&str], reason: &str) {
    let output = run_check(root, args, 2);
    assert!(output.stdout.is_empty(), "{args:?}");
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains(reason), "Expected {reason:?} in {error}");
}

fn migration_args<'a>(codes: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let args = ["--select", codes, "--fix", "--allow-migration", codes];
    [&args, extra].concat()
}

#[track_caller]
fn migrate_in_both_orders(path: &Path, source: &str, a: &str, b: &str) -> String {
    let both = format!("{a},{b}");
    let fix = |codes: &str, status| {
        let report = check_json(
            path.parent().unwrap(),
            &["--select", &both, "--fix", "--allow-migration", codes],
            status,
        );
        assert_eq!(
            report["changed"],
            serde_json::json!([path.file_name().unwrap().to_str().unwrap()]),
            "{codes}"
        );
        report
    };
    fs::write(path, source).unwrap();
    fix(&both, 0);
    let expected = fs::read_to_string(path).unwrap();
    for (first, second) in [(a, b), (b, a)] {
        fs::write(path, source).unwrap();
        let report = fix(first, 1);
        let remaining: std::collections::BTreeSet<_> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["code"].as_str().unwrap())
            .collect();
        assert_eq!(remaining, second.split(',').collect(), "{first}");
        fix(second, 0);
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            expected,
            "applied {first} first"
        );
    }
    expected
}

#[track_caller]
fn check_json(root: &Path, args: &[&str], status: i32) -> serde_json::Value {
    let args = [&["--json"], args].concat();
    let report = parse_json(&check(root, &args, status));
    let incomplete =
        args.contains(&"--strict") && !report["skipped"].as_array().unwrap().is_empty();
    assert_eq!(status == 2, incomplete, "{args:?}");
    report
}

#[track_caller]
fn assert_contains(field: &serde_json::Value, text: &str) {
    assert!(
        field.as_str().is_some_and(|s| s.contains(text)),
        "Expected {text:?} in {field}"
    );
}

#[track_caller]
fn parse_json(output: &str) -> serde_json::Value {
    match serde_json::from_str(output) {
        Ok(value) => value,
        Err(err) => panic!("Invalid JSON report: {err}: {output}"),
    }
}

#[test]
fn only_root_dependency_requests_need_project_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    fs::write(root.join("pyproject.toml"), "[").unwrap();

    let workflow = "jobs:\n  a:\n    steps:\n      - run: uv sync --group test";
    let hook = |arg| {
        format!(
            "[[repos]]\nrepo='https://github.com/astral-sh/ty-pre-commit'\n[[repos.hooks]]\nid='ty'\nargs=['{arg}']\n"
        )
    };
    for (code, path, other, local) in [
        (
            "DOC104",
            "AGENTS.md",
            "Try pip install demo[test]",
            "`pip install demo[test]`",
        ),
        (
            "DOC109",
            "AGENTS.md",
            "`uv run app --group test`",
            "`uv sync --group test`",
        ),
        (
            "CI116",
            ".github/workflows/test.yml",
            &format!("{workflow}\n        working-directory: subdir"),
            workflow,
        ),
        (
            "NOX107",
            "noxfile.py",
            "mqt.nox.tests(s, install_args=['--project=other','--group=test'])",
            "mqt.nox.tests(s, install_args=['--group=test'])",
        ),
        (
            "PREK105",
            "prek.toml",
            &hook("--extra-index-url=example"),
            &hook("--extra=test"),
        ),
    ] {
        let args = ["--isolated", "--select", code, path];
        fs::write(root.join(path), other).unwrap();
        check_json(root, &args, 0);
        fs::write(root.join(path), local).unwrap();
        check_error(root, &args, "pyproject.toml: TOML parse error");
    }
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
    check_error(
        dir.path(),
        &["--isolated", "--select", "NOX101", "noxfile.py"],
        "Cannot parse noxfile.py",
    );
    check_error(
        dir.path(),
        &["--isolated", "--select", "DOCC102", "note.md"],
        "Unknown rule or category",
    );
}

#[test]
fn migration_approval_requires_a_write() {
    let dir = tempfile::tempdir().unwrap();
    for option in ["--diff", "--show-plan"] {
        check_error(
            dir.path(),
            &["--select", "CPP106", option, "--allow-migration", "CPP106"],
            "--allow-migration",
        );
    }
}

#[cfg(unix)]
#[test]
fn a_patch_header_cannot_truncate_a_filename() {
    let dir = tempfile::tempdir().unwrap();
    let name = "guide.md\tπ\n\"x\\.md";
    fs::write(
        dir.path().join(name),
        "[a](https://arxiv.org/pdf/2311.03454)",
    )
    .unwrap();
    let patch = check(dir.path(), &["--select", "DOC102", "--diff"], 1);
    assert_eq!(
        patch.lines().take(2).collect::<Vec<_>>(),
        [
            r#"--- "a/guide.md\011π\012\042x\134.md""#,
            r#"+++ "b/guide.md\011π\012\042x\134.md""#
        ]
    );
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
    let fix = ["--select", "DOC102", "--fix"];
    check_error(root, &fix, "Cannot safely update b.md");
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
    check_error(
        dir.path(),
        &["--select", "DOC102", "--fix", "link.md"],
        "Expected a regular file",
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
    let mut report = parse_json(&all);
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
    check_error(root, &[], "Configure MQT Checks in one file only");
    fs::remove_file(root.join("mqt-checks.toml")).unwrap();
    report["inputs"] = serde_json::json!(["note.md", "pyproject.toml"]);
    assert_eq!(report, check_json(root, &[], 0));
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
    let report = check_json(root, &["--strict", "--select", "DOC,NOX", "--fix"], 2);
    assert_eq!(report["changed"], serde_json::json!([]));
    assert_eq!(fs::read_to_string(root.join("note.md")).unwrap(), note);
}

#[test]
fn explicit_files_respect_the_same_build_and_vendor_boundaries_as_directories() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = "`uv add mqt-demo[extra]`";
    for path in ["vendor/lib.md", "pkg/target/guide.md", ".venv/example.md"] {
        let copy = root.join(path);
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::write(&copy, source).unwrap();
        check(root, &["--fix", path], 0);
        assert_eq!(fs::read_to_string(copy).unwrap(), source);
    }
    fs::write(root.join("guide.md"), source).unwrap();
    check(root, &["--fix"], 0);
    assert_eq!(
        fs::read_to_string(root.join("guide.md")).unwrap(),
        r#"`uv add "mqt-demo[extra]"`"#
    );
}

#[test]
fn shared_inputs_can_be_required_or_optional() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let inputs =
        |codes: &str| check_json(root, &["--show-plan", "--select", codes], 0)["inputs"].clone();
    fs::write(root.join("noxfile.py"), "").unwrap();
    assert_eq!(inputs("BIND101,BIND104"), serde_json::json!([]));
    assert_eq!(inputs("NOX101,NOX103"), serde_json::json!(["noxfile.py"]));

    fs::write(
        root.join("pyproject.toml"),
        "[tool.mqt-checks.per-file-ignores]\n'noxfile.py'=['BIND101']",
    )
    .unwrap();
    assert_eq!(inputs("BIND101"), serde_json::json!([]));
    assert_eq!(
        inputs("BIND101,BIND104"),
        serde_json::json!(["noxfile.py", "pyproject.toml"])
    );
}

#[test]
fn all_selects_the_catalog_and_respects_exceptions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let all = check_json(root, &["--select", "ALL", "--show-plan"], 0);
    let codes: Vec<_> = mqt_checks::rules::RULES.iter().map(|r| r.code).collect();
    assert_eq!(all["selected"], serde_json::json!(codes));
    assert_eq!(check_json(root, &["--isolated", "--show-plan"], 0), all);
    fs::write(
        root.join("pyproject.toml"),
        "[tool.mqt-checks]\nselect = []",
    )
    .unwrap();
    assert_eq!(check_json(root, &[], 0)["selected"], serde_json::json!([]));

    fs::write(
        root.join("pyproject.toml"),
        r#"
[tool.mqt-checks]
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
    let report = check_json(root, &[], 1);
    assert_eq!(
        report["inputs"],
        serde_json::json!(["note.md", "pyproject.toml"])
    );
    assert_eq!(report["diagnostics"][0]["code"], "DOC102");
    check(root, &["--select", "NOX"], 0);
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
    auto ir = mlir::parseSourceString<mlir::ModuleOp>(source, &context);
    ASSERT_TRUE(ir);
    ASSERT_TRUE(succeeded(verify(*ir)));
    checkBody(*ir);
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
    let args = [
        "--select",
        "DOC102,MLIR101,MLIR102,CPP106,CMAKE101",
        "--diff",
    ];
    let preview = run_check(root, &args, 1);
    assert!(!preview.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&preview.stderr).contains("error["));
    let strict = run_check(root, &[&args[..], &["--strict"]].concat(), 2);
    assert!(strict.stdout.is_empty());
    let text = String::from_utf8(strict.stderr).unwrap();
    assert!(text.contains("README.md:2:11"));
    assert!(text.contains("op.cpp:5:5"));
    assert!(text.contains("ASSERT_TRUE(succeeded(verify(*ir)));"));
    assert!(!text.contains("checkBody"));
    assert!(text.contains("Apply automatically with --fix"));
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
            "DOC102 1 0 1 0 arxiv-abstract",
        ]
    );
    let after = check(root, &["--statistics", "--fix"], 0);
    assert_eq!(rows(after), summary[..1]);
    for option in ["--json", "--show-plan", "--diff"] {
        check_error(root, &["--statistics", option], "statistics");
    }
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
        check_json(root, &args, 0)["inputs"].clone()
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
