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

use super::{assert_contains, check, check_json};
use std::fs;

#[test]
fn stubs_check_the_active_prek_config_and_consider_all_aliases() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let config = "prek.toml";
    fs::write(root.join(".pre-commit-config.yaml"), "repos: []").unwrap();
    fs::write(
        root.join("noxfile.py"),
        "mqt.nox.stubs(s, modules=['demo'])\n",
    )
    .unwrap();
    let hooks = r#"minimum_prek_version="0.6.0"
repos=[{repo="local",hooks=[
        {id="headers",alias="license-tools",types=["file","text"]},
        {id="ruff-check",types_or=["python"]},
        {id="stubs",alias="ruff-check",types_or=["pyi"]},
        {id="ruff-format",stages=["pre-push"]},
    ]}]"#;
    fs::write(root.join(config), hooks).unwrap();
    let result =
        |file: &str, status| check_json(root, &["--select", "PREK", "--strict", file], status);
    for file in ["noxfile.py", config, ".pre-commit-config.yaml"] {
        let report = result(file, 1);
        assert_eq!(report["inputs"], serde_json::json!(["noxfile.py", config]));
        let issues = report["diagnostics"].as_array().unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0]["code"], "PREK102");
        let related = &issues[0]["related"];
        assert_eq!(related["path"], config);
        assert_eq!(related["line"], 6);
        assert_eq!(
            related["bytes"]["start"],
            hooks.find("ruff-format").unwrap()
        );
        assert_contains(&issues[0]["message"], "ruff-format");
    }
    fs::write(root.join(config), hooks.replace("pre-push", "manual")).unwrap();
    assert_eq!(result(config, 0)["diagnostics"], serde_json::json!([]));
    fs::write(
        root.join(config),
        format!(
            "default_stages=['pre-push']\n{}",
            hooks.replace("pre-push", "manual")
        ),
    )
    .unwrap();
    assert_eq!(
        result(config, 1)["diagnostics"].as_array().unwrap().len(),
        2
    );
    fs::remove_file(root.join(config)).unwrap();
    assert_eq!(
        result("noxfile.py", 1)["diagnostics"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    fs::write(root.join("noxfile.py"), "other.stubs(s, modules=['demo'])").unwrap();
    assert_eq!(result(".", 0)["diagnostics"], serde_json::json!([]));
}

#[test]
fn ruff_priorities_follow_both_configuration_precedences() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let toml = root.join("pyproject.toml");
    let hooks = r#"[tool.ruff]
fix = true
[tool.prek]
repos = [{repo = "https://github.com/astral-sh/ruff-pre-commit", hooks = [
    {id = "ruff-format", priority = 2}, # π
    {id = "ruff-check", priority = 11}
]}]
"#
    .replace('\n', "\r\n");
    fs::write(&toml, &hooks).unwrap();
    let run = |file: &str, status| {
        check_json(
            root,
            &[
                "--select",
                "PREK103",
                "--strict",
                "--fix",
                "--allow-migration",
                "PREK103",
                file,
            ],
            status,
        )
    };
    fs::write(root.join(".ruff.toml"), "fix = false").unwrap();
    assert_eq!(run(".", 0)["changed"], serde_json::json!([]));
    fs::write(root.join(".ruff.toml"), "fix-only = true").unwrap();
    assert_eq!(
        run(".ruff.toml", 0)["changed"],
        serde_json::json!(["pyproject.toml"])
    );
    assert_eq!(
        fs::read_to_string(toml).unwrap(),
        hooks.replace("2}", "11}").replace("11}\r", "2}\r")
    );

    let yaml = root.join(".pre-commit-config.yaml");
    for extra in ["", "&shared"] {
        let priority = if extra.is_empty() { 3 } else { 4 };
        let source = format!(
            "repos:\n  - {extra}\n    repo: https://github.com/astral-sh/ruff-pre-commit\n    hooks:\n      - {{id: ruff-check, priority: {priority}}}\n      - {{id: ruff-format, priority: 3}}\n"
        );
        fs::write(&yaml, &source).unwrap();
        let report = run("pyproject.toml", 1);
        let issue = &report["diagnostics"][0];
        assert_eq!(issue["code"], "PREK103");
        assert_eq!(issue["related"]["line"], 6);
        assert!(issue["replacement"].is_null());
        assert_eq!(fs::read_to_string(&yaml).unwrap(), source);
    }
}

#[test]
fn ty_migrations_respect_hook_arguments_and_the_selected_project() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let repo = "https://github.com/astral-sh/ty-pre-commit";
    let project = "[project]\nname = 'probe'\n[project.optional-dependencies]\ndocs = []\n";
    let args = [
        "--select",
        "PREK105,PREK106",
        "--strict",
        "--fix",
        "--allow-migration",
        "PREK105,PREK106",
        "pyproject.toml",
    ];
    for config in ["prek.toml", "pyproject.toml", ".pre-commit-config.yaml"] {
        let path = root.join(config);
        fs::write(root.join("pyproject.toml"), project).unwrap();
        let data = if config.ends_with(".toml") {
            let prefix = if config == "pyproject.toml" { format!("{project}[tool.prek]\n") } else { String::new() };
            format!(r#"{prefix}repos = [{{repo="{repo}",hooks=[{{id="ty",pass_filenames=true,args=["--group", "docs"]}}]}}]"#)
        } else {
            format!("repos:\n  - repo: {repo}\n    hooks:\n      - id: ty\n        pass_filenames: true\n        args: ['--group', 'docs'] # π\n")
        }.replace('\n',"\r\n");
        let custom = data.replace(repo, &format!("{repo}.git.git"));
        fs::write(&path, &custom).unwrap();
        check(root, &args, 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), custom);
        fs::write(&path, &data).unwrap();
        check(root, &args, 0);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            data.replace("true", "false").replace("--group", "--extra")
        );
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn ty_selectors_point_to_their_declarations_and_preserve_flag_separators() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("pyproject.toml"), "[project]\nname='probe'\n[project.optional-dependencies]\nuse_qpu=[]\n[dependency-groups]\ntest-base=[]\n").unwrap();
    let config = root.join(".pre-commit-config.yaml");
    let source = "repos:
  - repo: https://github.com/astral-sh/ty-pre-commit
    hooks:
      - id: ty
        args:
          - --extra=Test_Base
          - '--extra' # keep this
          - 'TEST.BASE'
          - --extra=Use.QPU
";
    fs::write(&config, source).unwrap();
    let args = [
        "--select",
        "PREK105",
        "--fix",
        "--allow-migration",
        "PREK105",
    ];
    let result = check_json(root, &args[..2], 1);
    let diagnostics = result["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 3);
    assert_eq!(diagnostics[0]["related"]["line"], 6);
    assert_eq!(diagnostics[2]["related"]["line"], 4);
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(config).unwrap(),
        source
            .replace("--extra=Test_Base", "--group=test-base")
            .replace("'--extra'", "'--group'")
            .replace("TEST.BASE", "test-base")
            .replace("Use.QPU", "use_qpu")
    );
}

#[test]
fn ty_leaves_redirected_commands_and_exclusive_groups_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("pyproject.toml"),
        "[project]\nname='probe'\n[dependency-groups]\ntyping=[]\ndev=[]\n",
    )
    .unwrap();
    let path = root.join(".pre-commit-config.yaml");
    let source = r"repos:
  - repo: https://github.com/astral-sh/ty-pre-commit
    hooks:
      - {id: ty, args: [--no-project, --extra=typing]}
      - {id: ty, entry: custom, pass_filenames: true}
      - {id: ty, args: [--only-dev, --extra=typing]}
      - {id: ty, args: [--only-group=typo]}
      - {id: ty, args: [--no-dev, --extra=dev]}
  - repo: local
    hooks:
      - {id: ty, pass_filenames: true}
";
    fs::write(&path, source).unwrap();
    let r = check_json(
        root,
        &[
            "--select",
            "PREK105,PREK106",
            "--strict",
            "--fix",
            "--allow-migration",
            "PREK105,PREK106",
        ],
        1,
    );
    assert_eq!(r["diagnostics"].as_array().unwrap().len(), 3);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
}

#[test]
fn validate_pyproject_must_receive_the_root_file_at_commit_time() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = ".pre-commit-config.yaml";
    let config = root.join(path);
    let project = root.join("pyproject.toml");
    let run = |status| check_json(root, &["--select", "PREK108", "--strict", path], status);
    let hooks = "repos:
  - repo: https://github.com/henryiii/validate-pyproject-schema-store
    rev: 2026.12.19
    hooks:
      - id: validate-pyproject
";
    fs::write(&config, "repos: []").unwrap();
    run(0);
    fs::write(&project, "[project]\nname = 'demo'").unwrap();
    run(1);
    fs::write(&config, hooks.replace("store\n", "store.git.git\n")).unwrap();
    run(1);
    fs::write(&config, format!("exclude: ^vendor/\n{hooks}")).unwrap();
    run(0);

    for option in [
        "stages: [manual]",
        "types: [python]\n        always_run: true",
        "pass_filenames: false",
        "files: ^src/",
        "exclude: {glob: ['src/**', '*.toml']}",
        "entry: echo",
        "args: [--version]",
        "additional_dependencies: []",
    ] {
        fs::write(&config, format!("{hooks}        {option}\n")).unwrap();
        let result = run(1);
        assert_eq!(result["diagnostics"][0]["primary"]["line"], 5);
    }
    for global in [
        "default_stages: [manual]",
        "exclude: ^pyproject",
        "files: {glob: '*.py'}",
    ] {
        fs::write(&config, format!("{global}\n{hooks}")).unwrap();
        run(1);
    }
    fs::write(
        root.join("prek.toml"),
        r#"repos = [
        { repo = "https://github.com/henryiii/validate-pyproject-schema-store.git", hooks = [
            { id = "validate-pyproject", files = { glob = "*.toml" } },
        ] }
    ]"#,
    )
    .unwrap();
    run(0);
}

#[test]
fn rumdl_needs_a_markdown_hook_and_shortcut_checks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let args = [
        "--select",
        "PREK107",
        "--fix",
        "--allow-migration",
        "PREK107",
    ];
    fs::write(root.join("CHANGELOG.md"), "## [1.0.0]\n\nSee [#42].").unwrap();
    check(root, &args, 1);
    let config = root.join(".rumdl.toml");
    let source = "[MD052] # keep\r\nshortcut-syntax = false\r\n";
    fs::write(&config, source).unwrap();
    for hook in [
        "id: rumdl-fmt",
        "id: rumdl, types: [python]",
        "id: rumdl, stages: [pre-push]",
        "id: rumdl, args: [--isolated]",
        "id: rumdl, args: [--disable, MD052]",
        "id: rumdl, args: [-dMD052]",
    ] {
        fs::write(
            root.join(".pre-commit-config.yaml"),
            format!("repos: [{{repo: local, hooks: [{{{hook}}}]}}]"),
        )
        .unwrap();
        check(root, &args, 1);
        assert_eq!(fs::read_to_string(&config).unwrap(), source);
    }
    fs::write(
        root.join("prek.toml"),
        r#"repos=[{repo="local",hooks=[{id="rumdl",args=["--fix"]}]}]"#,
    )
    .unwrap();
    check(root, &args, 0);
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&config).unwrap(),
        source.replace("false", "true")
    );
    for settings in [
        "[global]\ndisable = ['MD052']\n[MD052]",
        "[global]\nenable = ['MD013']\n[MD052]",
        "[MD052]\nenabled = false",
        "[global]\nextend-disable=['all']\n[MD052]\nenabled=true",
    ] {
        let disabled = format!("{settings}\nshortcut-syntax = true\n");
        fs::write(&config, &disabled).unwrap();
        let d = check_json(root, &args, 1);
        assert!(d["diagnostics"][0]["replacement"].is_null());
        assert_eq!(fs::read_to_string(&config).unwrap(), disabled);
    }
    let project = root.join("pyproject.toml");
    fs::write(&project, "[tool.rumdl.MD052]\nshortcut-syntax=true").unwrap();
    check(root, &args, 1);
    fs::write(&config, "[global]\nenable=['MD052']\n").unwrap();
    check(root, &args, 0);
    assert!(
        fs::read_to_string(&config)
            .unwrap()
            .contains("[MD052]\nshortcut-syntax = true")
    );
    fs::remove_file(config).unwrap();
    check(root, &args, 0);
}

#[test]
fn enforce_the_prek_minimum_in_the_active_configuration() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let args = [
        "--select",
        "PREK109",
        "--fix",
        "--allow-migration",
        "PREK109",
    ];
    let yaml = root.join(".pre-commit-config.yaml");
    let repos = "repos:\r\n  - repo: builtin\r\n    hooks: [{id: check-yaml}]\r\n";
    fs::write(&yaml, format!("# π\r\n{repos}")).unwrap();
    check(root, &args[..3], 1);
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&yaml).unwrap(),
        format!("# π\r\nminimum_prek_version: \"0.6.0\"\r\n\r\n{repos}")
    );
    for version in ["0.6.0", "0.7.0", "1.0.0-rc.1"] {
        fs::write(&yaml, format!("minimum_prek_version: {version}\r\n{repos}")).unwrap();
        check(root, &args[..2], 0);
    }
    fs::write(
        &yaml,
        format!("minimum_prek_version: &old '0.5.0'\r\n{repos}"),
    )
    .unwrap();
    check(root, &args, 1);
    for (name, header) in [("prek.toml", ""), ("pyproject.toml", "[tool.prek]\n")] {
        let path = root.join(name);
        let repos = "repos = [{repo='builtin', hooks=[{id='check-yaml'}]}]\n";
        if name == "pyproject.toml" {
            fs::remove_file(&yaml).unwrap();
        }
        for previous in ["", "minimum_prek_version = '0.5.0'\n"] {
            fs::write(&path, format!("{header}{previous}{repos}")).unwrap();
            check(root, &args, 0);
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                format!("{header}minimum_prek_version = \"0.6.0\"\n{repos}")
            );
        }
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn check_conflict_markers_even_without_a_merge_in_progress() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".pre-commit-config.yaml");
    let args = [
        "--select",
        "PREK110",
        "--fix",
        "--allow-migration",
        "PREK110",
    ];
    let config = "repos:\r\n  - repo: https://github.com/pre-commit/pre-commit-hooks\r\n    rev: v6.0.0\r\n    hooks:\r\n      - id: ";
    let tail = "end-of-file-fixer\r\n        priority: 1\r\n";
    let name = "check-merge-conflict";
    let setting = "args: [--assume-in-merge]";
    let expected =
        format!("{config}{name}\r\n        {setting}\r\n        priority: 0\r\n      - id: {tail}");
    for before in [
        format!("{config}{tail}"),
        expected.replace(&format!("        {setting}\r\n"), ""),
    ] {
        fs::write(&path, &before).unwrap();
        check(dir.path(), &args[..3], 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        check(dir.path(), &args, 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
    for manual in [
        "args: []",
        "entry: custom",
        "stages: [pre-push]",
        "pass_filenames: false",
        "args: [--, --assume-in-merge]",
    ] {
        let before = expected.replace(setting, manual);
        fs::write(&path, &before).unwrap();
        check(dir.path(), &args, 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
    }
    let disabled = format!("default_stages: [pre-push]\r\n{config}{tail}");
    fs::write(&path, &disabled).unwrap();
    check(dir.path(), &args, 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), disabled);
    let toml = dir.path().join("prek.toml");
    let before = r#"repos = [{repo='builtin', hooks=[{id='check-merge-conflict'}]}]"#;
    fs::write(&toml, before).unwrap();
    check(dir.path(), &args, 0);
    assert_eq!(
        fs::read_to_string(&toml).unwrap(),
        before.replace("conflict'", r#"conflict', args = ["--assume-in-merge"]"#)
    );
    for repo in [
        "local",
        "builtin.git",
        "https://github.com/pre-commit/pre-commit-hooks.git.git",
    ] {
        let custom = before.replace("builtin", repo);
        fs::write(&toml, &custom).unwrap();
        check(dir.path(), &args, 0);
        assert_eq!(fs::read_to_string(&toml).unwrap(), custom);
    }
}

#[test]
fn opt_in_to_whitespace_staging_without_activating_custom_hooks() {
    let dir = tempfile::tempdir().unwrap();
    let yaml = dir.path().join(".pre-commit-config.yaml");
    let source = r#"repos:
  - repo: builtin
    hooks:
      - id: end-of-file-fixer
        priority: 1
      - id: trailing-whitespace
        stage_fixed: false # whitespace
      - id: check-yaml
      - id: trailing-whitespace
        entry: another-command
      - id: end-of-file-fixer
        stages: [manual]
  - repo: local
    hooks: [{id: trailing-whitespace}]
"#
    .replace('\n', "\r\n");
    let only = ["--select", "PREK110,PREK111", "--fix"];
    let mut args = Vec::from(only);
    args.extend(["--allow-migration", "PREK110,PREK111"]);
    fs::write(&yaml, &source).unwrap();
    let report = check_json(dir.path(), &only, 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 3);
    assert_eq!(fs::read_to_string(&yaml).unwrap(), source);
    check(dir.path(), &args, 0);
    let fixed = fs::read_to_string(&yaml).unwrap();
    let expected = source
        .replace("        priority: 1", "        stage_fixed: true\r\n        priority: 1")
        .replace("false #", "true #")
        .replacen(
            "      - id: end",
            "      - id: check-merge-conflict\r\n        args: [--assume-in-merge]\r\n        priority: 0\r\n      - id: end",
            1,
        );
    assert_eq!(fixed, expected);
    check(dir.path(), &only, 0);
}

#[test]
fn ruff_defaults_and_priority_repairs_do_not_overlap() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".pre-commit-config.yaml");
    let source = r#"repos:
  - repo: https://github.com/astral-sh/ruff-pre-commit
    rev: v0.17.8
    hooks:
      - id: ruff-check
        args: [--fix]
        priority: 12
        require_serial: true
      - id: ruff-format
        types_or: [markdown, python, pyi, jupyter]
        priority: 3
"#
    .replace('\n', "\r\n");
    let clean = source
        .replace("        require_serial: true\r\n", "")
        .replace("        types_or: [markdown, python, pyi, jupyter]\r\n", "");
    let args = [
        "--select",
        "PREK103,PREK112",
        "--strict",
        "--fix",
        "--allow-migration",
        "PREK103",
    ];
    for in_steps in [true, false] {
        fs::write(&path, &source).unwrap();
        if in_steps {
            check(dir.path(), &args[..4], 1);
            assert_eq!(fs::read_to_string(&path).unwrap(), clean);
        }
        check(dir.path(), &args, 0);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            clean
                .replace("priority: 3", "priority: 12")
                .replacen("priority: 12", "priority: 3", 1)
        );
    }
    for other in [
        source.replace("v0.17.8", "v0.16.4"),
        source.replace("astral-sh", "another"),
        source.replace("v0.17.8", "main"),
        source.replace("v0.17.8", "v1.0.0"),
        source.replace("v0.17.8", "v0.17.08"),
        source.replace("true", "false").replace("markdown, ", ""),
    ] {
        fs::write(&path, other).unwrap();
        check(dir.path(), &["--select", "PREK112"], 0);
    }
}

#[test]
fn ruff_defaults_preserve_comments_and_manual_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("prek.toml");
    let source = r#"[[repos]]
repo = "https://github.com/astral-sh/ruff-pre-commit.git"
rev = "v0.16.5"
[[repos.hooks]]
id = "ruff-check"
types_or = ["python", "pyi", "jupyter"]
require_serial = true # explain why
[[repos.hooks]]
id = "ruff-format"
types_or = ["python", "pyi"]
require_serial = false
"#;
    fs::write(&path, source).unwrap();
    let args = ["--select", "PREK112", "--fix"];
    let result = check_json(dir.path(), &args, 1);
    let diagnostics = result["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1);
    assert!(diagnostics[0]["replacement"].is_null());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("types_or = [\"python\", \"pyi\", \"jupyter\"]\n", "")
    );
}
