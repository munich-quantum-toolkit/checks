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

use super::{check, check_json, migrate_in_both_orders};
use std::{fs, path::Path};

fn migrate(root: &Path, codes: &str, status: i32) {
    check(
        root,
        &["--select", "LINT", "--fix", "--allow-migration", codes],
        status,
    );
}

#[test]
fn lint_policy_follows_tool_precedence_and_preserves_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = "[tool.ruff.lint]\nselect = ['ALL']\n[tool.ty.rules]\nall = 'error'\n";
    fs::write(root.join("pyproject.toml"), project).unwrap();
    let base = "[lint]\nselect = ['F']\n";
    fs::write(root.join("ruff.toml"), base).unwrap();
    let ruff = "[lint]\r\nextend-select = [\r\n  'B006', # bugbear\r\n]\r\nignore = ['B']\r\n[format]\r\ndocstring-code-format = true\r\n";
    fs::write(root.join(".ruff.toml"), ruff).unwrap();
    let ty = "[terminal] # loud\r\nerror-on-warning=true\r\n";
    fs::write(root.join("ty.toml"), ty).unwrap();
    let report = check_json(
        root,
        &["--select", "LINT", "--strict", "--fix", "pyproject.toml"],
        1,
    );
    assert_eq!(
        report["inputs"],
        serde_json::json!([".ruff.toml", "pyproject.toml", "ty.toml"])
    );
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 2);
    migrate(root, "LINT101,LINT102", 0);
    assert_eq!(
        fs::read_to_string(root.join(".ruff.toml")).unwrap(),
        ruff.replace("'B006',", "\"ALL\",\r\n  'B006',")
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
    assert!(check(root, &["--select", "LINT", "--diff"], 1).contains("ALL"));
}

#[test]
fn blanket_ruff_ignore_requires_review_even_when_all_is_selected() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("ruff.toml"),
        "[lint]\nselect = ['ALL']\nignore = ['ALL']",
    )
    .unwrap();
    let report = check_json(dir.path(), &["--select", "LINT101"], 1);
    assert_eq!(report["diagnostics"][0]["code"], "LINT101");
    assert!(report["diagnostics"][0]["replacement"].is_null());
}

#[test]
fn python_projects_start_with_both_linters_even_without_explicit_tables() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = "[project]\r\nname = 'sample'\r\n";
    fs::write(&path, source).unwrap();
    let report = check_json(dir.path(), &["--select", "LINT", "--fix"], 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 3);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    migrate(dir.path(), "LINT101,LINT102,LINT103", 0);
    let migrated = fs::read_to_string(&path).unwrap();
    assert_eq!(
        migrated,
        format!(
            "{source}\r\n[tool.ruff.format]\r\ndocstring-code-format = true\r\n\r\n[tool.ruff.lint]\r\nselect = [ \"ALL\" ]\r\n\r\n[tool.ty.rules]\r\nall = \"error\"\r\n"
        )
    );
    fs::write(&path, source).unwrap();
    migrate(dir.path(), "LINT103", 1);
    migrate(dir.path(), "LINT102", 1);
    migrate(dir.path(), "LINT101", 0);
    assert_eq!(fs::read_to_string(&path).unwrap(), migrated);
    fs::write(path, "[tool.mqt-checks]\nselect = ['ALL']\n").unwrap();
    check(dir.path(), &["--select", "LINT"], 0);
}

#[test]
fn implicit_linter_defaults_do_not_count_as_all() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let ruff = "[lint] # keep\nignore = ['B006']\n[format]\ndocstring-code-format = true\n";
    fs::write(root.join("ruff.toml"), ruff).unwrap();
    fs::write(root.join("ty.toml"), "").unwrap();
    migrate(root, "LINT101,LINT102", 0);
    assert_eq!(
        fs::read_to_string(root.join("ruff.toml")).unwrap(),
        ruff.replace("# keep", "# keep\nselect = [ \"ALL\" ]")
    );
    assert_eq!(
        fs::read_to_string(root.join("ty.toml")).unwrap(),
        "[rules]\nall = \"error\"\n"
    );
}

#[test]
fn ruff_can_drop_redundant_lists_but_keeps_more_specific_selections() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ruff.toml");
    for (options, list, expected) in [
        ("ignore = ['B006']", "['B','TID251']", r#"[ "ALL" ]"#),
        ("ignore = ['F']", "['F401']", r#"["ALL", 'F401']"#),
        (
            "explicit-preview-rules = true",
            "['AIR003']",
            r#"["ALL", 'AIR003']"#,
        ),
        (
            "pydocstyle.convention = 'google'",
            "['D400']",
            r#"["ALL", 'D400']"#,
        ),
        ("ignore = []", "[]", r#"[ "ALL" ]"#),
    ] {
        let source = format!("[lint]\n{options}\nselect = {list}\n");
        fs::write(&path, &source).unwrap();
        migrate(dir.path(), "LINT101", 1);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            source.replace(&format!("select = {list}"), &format!("select = {expected}"))
        );
    }
}

#[test]
fn keep_settings_in_their_own_table_when_inserting_a_sibling() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("pyproject.toml");
    fs::write(root.join("renovate.json"), "{}").unwrap();
    let run = |codes, allowed, status| {
        check(
            root,
            &["--select", codes, "--fix", "--allow-migration", allowed],
            status,
        )
    };
    for (header, codes, key) in [
        ("[tool.uv]", "LINT101,LINT102,PKG110", "required-version"),
        (
            "[tool.repo-review.ignore]",
            "LINT101,DOC101,REV101",
            "GH200",
        ),
    ] {
        let source = format!("[project]\n{header}");
        fs::write(&path, &source).unwrap();
        run(codes, codes, 0);
        let result = fs::read_to_string(&path).unwrap();
        assert_eq!(result.matches(key).count(), 1, "{result}");
        let (_, table) = result.split_once(header).unwrap();
        assert!(table.split('[').next().unwrap().contains(key), "{result}");
    }
    fs::write(&path, "[project]\n[tool.repo-review.ignore]").unwrap();
    run("LINT101,DOC101,REV101", "DOC101", 1);
}

#[test]
fn format_ruff_docstring_examples_and_preserve_unrelated_options() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = "[tool.ruff.format]\r\ndocstring-code-format = false # examples\r\nquote-style = 'single'\r\n";
    fs::write(&path, source).unwrap();
    let args = [
        "--select",
        "LINT103",
        "--fix",
        "--allow-migration",
        "LINT103",
    ];
    check(dir.path(), &args[..3], 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    check(dir.path(), &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("false", "true")
    );
    check(dir.path(), &args, 0);
}

#[test]
fn format_precedes_lint_even_if_its_subtables_come_first() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ruff.toml");
    let source = "[lint.isort]\nlines-after-imports = 2\n[lint]\nselect = ['ALL']\n";
    fs::write(&path, source).unwrap();
    migrate(dir.path(), "LINT103", 0);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        format!("[format]\ndocstring-code-format = true\n{source}")
    );
}

#[test]
fn shared_ruff_preview_respects_overrides_and_independent_migrations() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("pyproject.toml");
    let root = "[tool.ruff]\r\npreview = true\r\n";
    let format = "[tool.ruff.format]\r\npreview = true";
    let both = format!("{root}{format}\r\n[tool.ruff.lint]\r\npreview = true\r\n");
    fs::write(&p, &both).unwrap();
    let report = check_json(dir.path(), &["--select", "LINT104", "--fix"], 1);
    let diagnostics = report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics[0]["primary"]["line"], 4);
    assert_eq!(diagnostics[0]["related"]["line"], 2);
    assert_eq!(fs::read_to_string(&p).unwrap(), both);
    for source in [
        both,
        format!("{root}{format}\r\n"),
        format!("{root}{format}  "),
    ] {
        fs::write(&p, &source).unwrap();
        migrate(dir.path(), "LINT101,LINT103,LINT104", 0);
        let expected = fs::read_to_string(&p).unwrap();
        assert_eq!(expected.matches("preview").count(), 1);
        assert_eq!(expected.ends_with('\n'), source.ends_with('\n'));
        fs::write(&p, &source).unwrap();
        migrate(dir.path(), "LINT104", 1);
        migrate(dir.path(), "LINT101,LINT103", 0);
        assert_eq!(fs::read_to_string(&p).unwrap(), expected);
    }
    let cfg = dir.path().join(".ruff.toml");
    for valid in [
        "preview = true\n[lint]\npreview = false\n",
        "[format]\npreview = true\n",
        "extend='base.toml'\npreview=true\n[format]\npreview=true\n",
    ] {
        fs::write(&cfg, valid).unwrap();
        check(dir.path(), &["--select", "LINT104"], 0);
    }
    let manual = "preview=false\nlint={preview=false}\n[format]\npreview=false # keep separate\n";
    fs::write(&cfg, manual).unwrap();
    let result = check_json(
        dir.path(),
        &[
            "--select",
            "LINT104",
            "--fix",
            "--allow-migration",
            "LINT104",
        ],
        1,
    );
    let issues = result["diagnostics"].as_array().unwrap();
    assert_eq!(issues.len(), 2);
    assert!(issues.iter().all(|issue| issue["replacement"].is_null()));
    assert_eq!(fs::read_to_string(&cfg).unwrap(), manual);
}

#[test]
fn ruff_namespace_uses_build_layout_and_the_active_config() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let p = root.join("pyproject.toml");
    let project = "[project]\nimport-namespaces = ['demo', 'demo.plugins']\n[build-system]\nbuild-backend = 'scikit_build_core.build'\n[tool.scikit-build]\nwheel.packages = ['python/demo']\n";
    fs::write(&p, project).unwrap();
    let cfg = root.join(".ruff.toml");
    let source = "namespace-packages = ['other', 'demo'] # keep\r\n";
    fs::write(&cfg, source).unwrap();
    let report = check_json(root, &["--select", "LINT105", "--fix", "pyproject.toml"], 1);
    let issue = &report["diagnostics"][0];
    assert_eq!(issue["primary"]["path"], ".ruff.toml");
    assert_eq!(issue["related"]["line"], 2);
    assert_eq!(fs::read_to_string(&cfg).unwrap(), source);
    check(
        root,
        &[
            "--select",
            "LINT105",
            "--fix",
            "--allow-migration",
            "LINT105",
            ".ruff.toml",
        ],
        0,
    );
    assert_eq!(
        fs::read_to_string(&cfg).unwrap(),
        source.replace("'demo'", "'python/demo'")
    );
    assert_eq!(fs::read_to_string(&p).unwrap(), project);
    for valid in [
        "namespace-packages = ['./python/demo/']",
        "namespace-packages = ['python']",
        "extend = 'base.toml'",
    ] {
        fs::write(&cfg, valid).unwrap();
        check(root, &["--select", "LINT105"], 0);
    }
    fs::remove_file(cfg).unwrap();
    fs::write(
        &p,
        project.replace("'python/demo'", "'python/demo', 'extras/demo'"),
    )
    .unwrap();
    check(root, &["--select", "LINT105"], 0);
}

#[test]
fn inserting_tool_tables_before_the_first_header_is_order_independent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = "[tool.uv]\r\n[project]\r\n";
    for code in ["LINT101", "LINT102"] {
        let result = migrate_in_both_orders(&path, source, code, "LINT103");
        assert!(result.starts_with("[tool.ruff.format]\r\n"));
        assert!(result.ends_with(source));
    }
    let source = "[tool.ruff]\n[tool.uv]\n[tool.ruff.lint.isort]\n[project]";
    let result = migrate_in_both_orders(&path, source, "LINT101", "LINT102,LINT103");
    assert!(
        result.find("[tool.ruff.lint]").unwrap() < result.find("[tool.ruff.lint.isort]").unwrap()
    );
}

#[test]
fn ruff_namespace_migration_composes_with_new_tables() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("pyproject.toml");
    let source = "[project]\nimport-namespaces = ['demo']\n[build-system]\nbuild-backend = 'maturin'\n[tool.maturin]\nmodule-name = 'demo.ffi'\npython-source = 'bindings'\n";
    let expected = migrate_in_both_orders(&p, source, "LINT101,LINT102,LINT103", "LINT105");
    assert!(expected.contains("[tool.ruff]\nnamespace-packages = [ \"bindings/demo\" ]"));
    let nested = format!("[tool.ruff.lint.isort]\n{source}");
    let result = migrate_in_both_orders(&p, &nested, "LINT103", "LINT105");
    assert!(result.starts_with("[tool.ruff]\n"));
    fs::write(&p, source).unwrap();
    let config = dir.path().join("ruff.toml");
    for prefix in ["", "\u{feff}", "\n\n"] {
        let result =
            migrate_in_both_orders(&config, &format!("{prefix}[lint]"), "LINT103", "LINT105");
        assert!(result.starts_with(&format!("{prefix}namespace-packages = ")));
        assert!(result.ends_with("\n[lint]"));
    }
    let source = "preview=true\n[lint]\npreview=true\r\n";
    let result = migrate_in_both_orders(&config, source, "LINT104", "LINT105");
    assert!(result.ends_with("preview=true\n[lint]\n"));
}
