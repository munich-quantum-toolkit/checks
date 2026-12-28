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
    let hooks = r#"repos=[{repo="local",hooks=[
        {id="headers",alias="license-tools",types=["file","text"]},
        {id="ruff-check",types_or=["python"]},
        {id="stubs",alias="ruff-check",types_or=["pyi"]},
        {id="ruff-format",stages=["pre-push"]},
    ]}]"#;
    fs::write(root.join(config), hooks).unwrap();
    let result = |file: &str| {
        let out = check(root, &["--select", "PREK", "--json", "--strict", file], 0);
        serde_json::from_str::<serde_json::Value>(&out).unwrap()
    };
    for file in ["noxfile.py", config, ".pre-commit-config.yaml"] {
        let report = result(file);
        assert_eq!(report["inputs"], serde_json::json!(["noxfile.py", config]));
        let issues = report["diagnostics"].as_array().unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0]["code"], "PREK102");
        assert!(
            issues[0]["message"]
                .as_str()
                .unwrap()
                .contains("ruff-format")
        );
    }
    fs::write(root.join(config), hooks.replace("pre-push", "manual")).unwrap();
    assert_eq!(result(config)["diagnostics"], serde_json::json!([]));
    fs::write(
        root.join(config),
        format!(
            "default_stages=['pre-push']\n{}",
            hooks.replace("pre-push", "manual")
        ),
    )
    .unwrap();
    assert_eq!(result(config)["diagnostics"].as_array().unwrap().len(), 2);
    fs::remove_file(root.join(config)).unwrap();
    assert_eq!(
        result("noxfile.py")["diagnostics"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    fs::write(root.join("noxfile.py"), "other.stubs(s, modules=['demo'])").unwrap();
    assert_eq!(result(".")["diagnostics"], serde_json::json!([]));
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
    let run = |file: &str| {
        let out = check(
            root,
            &[
                "--select",
                "PREK103",
                "--strict",
                "--json",
                "--fix",
                "--allow-migration",
                "PREK103",
                file,
            ],
            0,
        );
        serde_json::from_str::<serde_json::Value>(&out).unwrap()
    };
    fs::write(root.join(".ruff.toml"), "fix = false").unwrap();
    assert_eq!(run(".")["changed"], serde_json::json!([]));
    fs::write(root.join(".ruff.toml"), "fix-only = true").unwrap();
    assert_eq!(
        run(".ruff.toml")["changed"],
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
        let report = run("pyproject.toml");
        let issue = &report["diagnostics"][0];
        assert_eq!(issue["code"], "PREK103");
        assert_eq!(issue["related"]["line"], 6);
        assert!(issue["replacement"].is_null());
        assert_eq!(fs::read_to_string(&yaml).unwrap(), source);
    }
}

#[test]
fn uv_lock_uses_the_effective_project_minimum_and_skips_custom_commands() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let hooks = root.join("prek.toml");
    let source = r#"repos = [{repo = "https://github.com/astral-sh/uv-pre-commit.git", rev = '0.9.9', hooks = [{id = "uv-lock"}]}]
"#;
    let run = |file: &str| {
        let out = check(
            root,
            &[
                "--select",
                "PREK104",
                "--fix",
                "--allow-migration",
                "PREK104",
                "--json",
                file,
            ],
            0,
        );
        serde_json::from_str::<serde_json::Value>(&out).unwrap()
    };
    fs::write(
        root.join("pyproject.toml"),
        "[tool.uv]\nrequired-version = '>=0.9.0'",
    )
    .unwrap();
    fs::write(&hooks, source).unwrap();
    assert_eq!(run(".")["changed"], serde_json::json!([]));
    let uv = root.join("uv.toml");
    fs::write(&uv, "required-version = '>=0.10.0'").unwrap();
    assert_eq!(run("uv.toml")["changed"], serde_json::json!(["prek.toml"]));
    assert_eq!(
        fs::read_to_string(&hooks).unwrap(),
        source.replace("0.9.9", "0.10.0")
    );
    for field in [
        "args = ['--script=a.py']",
        "args = ['--project','other']",
        "args = ['--no-config']",
        "entry = 'other'",
        "language = 'system'",
    ] {
        fs::write(&hooks, source.replace("id =", &format!("{field}, id ="))).unwrap();
        assert_eq!(run(".")["changed"], serde_json::json!([]));
    }
    fs::write(&hooks, source).unwrap();
    fs::write(uv, "required-version = '>=0.10.0,<0.11'").unwrap();
    assert_eq!(run(".")["changed"], serde_json::json!([]));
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
    let out = check(
        root,
        &[
            "--select",
            "PREK105,PREK106",
            "--strict",
            "--json",
            "--fix",
            "--allow-migration",
            "PREK105,PREK106",
        ],
        1,
    );
    let r: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(r["diagnostics"].as_array().unwrap().len(), 3);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
}
