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
fn copies_the_build_requirement_only_on_request_and_rechecks_both_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("mqt-checks.toml"), r#"ignore = ["NOX"]"#).unwrap();
    let project = root.join("pyproject.toml");
    let script = root.join("noxfile.py");
    let source = concat!(
        "[build-system]\r\nrequires = ['nanobind~=3.1.0']\r\n",
        "[dependency-groups]\r\nBuild = [\r\n  'cmake',\r\n  'scikit-build-core',\r\n]\r\n",
    );
    let call = "mqt.nox.stubs(session, modules='mqt.sample._ext') # retain\n";
    fs::write(&project, source).unwrap();
    fs::write(&script, call).unwrap();
    let report = check(
        root,
        &["--select", "BIND", "--json", "--fix", "noxfile.py"],
        1,
    );
    let parsed: serde_json::Value = serde_json::from_str(&report).unwrap();
    let findings = parsed["diagnostics"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["code"], "BIND101");
    assert_eq!(findings[0]["related"]["path"], "noxfile.py");
    assert_eq!(fs::read_to_string(&project).unwrap(), source);
    assert_eq!(
        fs::read_to_string(&script).unwrap(),
        call.replace("'mqt.sample._ext'", "['mqt.sample._ext']")
    );
    for input in ["pyproject.toml", "noxfile.py"] {
        check(
            root,
            &[
                "--select",
                "BIND",
                "--fix",
                "--allow-migration",
                "BIND101",
                input,
            ],
            0,
        );
        assert_eq!(
            fs::read_to_string(&project).unwrap(),
            source.replace("  'scikit", "  'nanobind~=3.1.0',\r\n  'scikit")
        );
    }
}

#[test]
fn resolves_nested_includes_and_declines_ambiguous_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("pyproject.toml");
    fs::write(
        root.join("noxfile.py"),
        "mqt.nox.stubs(session, modules=names)\n",
    )
    .unwrap();
    for (before, after) in [
        ("[]", "['nanobind']"),
        ("['cmake']", "['cmake', 'nanobind']"),
    ] {
        let header = "[build-system]\nrequires=['nanobind']\n[dependency-groups]\nbuild=";
        fs::write(&project, format!("{header}{before}")).unwrap();
        check(
            root,
            &["--select", "BIND", "--fix", "--allow-migration", "BIND101"],
            0,
        );
        assert_eq!(
            fs::read_to_string(&project).unwrap(),
            format!("{header}{after}")
        );
    }
    let nested = r#"[dependency-groups]
build = [{include-group = 'Native.Dep'}]
native-dep = [{include-group = 'stubgen'}]
stubgen = ['NanoBind>=3']
"#;
    fs::write(&project, nested).unwrap();
    check(root, &["--select", "BIND"], 0);
    for input in [
        nested.replace("NanoBind", "nanobind-backend"),
        nested.replace("'NanoBind>=3'", "{include-group='build'}"),
        "[build-system]\nrequires=['nanobind', 'nanobind>=3']\n[dependency-groups]\nbuild=[]"
            .to_string(),
        "[build-system]\nrequires=['nanobind']\n[dependency-groups]\nbuild=[ # keep\n]".to_string(),
    ] {
        fs::write(&project, &input).unwrap();
        check(
            root,
            &["--select", "BIND", "--fix", "--allow-migration", "BIND101"],
            1,
        );
        assert_eq!(fs::read_to_string(&project).unwrap(), input);
    }
    fs::write(&project, "[dependency-groups]\ntest=[]").unwrap();
    check(root, &["--select", "BIND"], 0);
}

#[test]
fn distinguishes_empty_explicit_and_dynamic_modules() {
    let dir = tempfile::tempdir().unwrap();
    let source = r#"mqt.nox.stubs(session)
mqt.nox.stubs(session, modules=[])
mqt.nox.stubs(session, modules=())
mqt.nox.stubs(session, modules=None)
mqt.nox.stubs(session, modules="")
mqt.nox.stubs(session, modules="π._demo")
mqt.nox.stubs(session, modules="x.demo²")
mqt.nox.stubs(session, modules=("mqt.demo",))
mqt.nox.stubs(session, **options)
mqt.nox.stubs(session, modules=f"mqt.{name}")
other.stubs(session, modules="mqt.demo")
"#;
    let path = dir.path().join("noxfile.py");
    fs::write(&path, source).unwrap();
    let report = check(dir.path(), &["--select", "BIND102", "--json", "--fix"], 1);
    let parsed: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(parsed["diagnostics"].as_array().unwrap().len(), 6);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        source.replace(r#""π._demo""#, r#"["π._demo"]"#)
    );
}

#[test]
fn detects_conflicting_imports_in_the_same_generator_invocation() {
    let dir = tempfile::tempdir().unwrap();
    let source = r#"mqt.nox.stubs(session, modules=("π._native",
    "other._native", dynamic, f"test.{name}"))
mqt.nox.stubs(session, modules=["other._native"], output_dir="other")
"#;
    fs::write(dir.path().join("noxfile.py"), source).unwrap();
    let report = check(dir.path(), &["--select", "BIND103", "--json"], 1);
    let parsed: serde_json::Value = serde_json::from_str(&report).unwrap();
    let found = parsed["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["primary"]["line"], 2);
    assert_eq!(found[0]["related"]["line"], 1);
}

#[test]
fn checks_default_stub_names_from_each_input_without_reading_stubs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let package = root.join("python/mqt/demo");
    fs::create_dir_all(package.join("tree")).unwrap();
    fs::write(package.join("_native.pyi"), [0xff]).unwrap();
    fs::write(package.join("tree/__init__.pyi"), "").unwrap();
    fs::write(root.join("pyproject.toml"), "[project]\nname = 'mqt--demo'").unwrap();
    let source = r#"mqt.nox.stubs(session, modules=["mqt.demo.tree", "mqt.demo._native"],
    stubgen_args=["--pattern-file", "bindings/patterns.txt"])
mqt.nox.stubs(session, modules=["skip.custom"], output_dir="generated")
mqt.nox.stubs(session, modules=["skip.alt"], stubgen_args=["-Ogenerated"])
mqt.nox.stubs(session, modules=["skip.dynamic"], **kwargs)
mqt.nox.stubs(session, modules=["skip.args"], stubgen_args=options)
"#;
    fs::write(root.join("noxfile.py"), source).unwrap();
    check(root, &["--select", "BIND104", "--strict"], 0);
    fs::rename(package.join("_native.pyi"), package.join("_old.pyi")).unwrap();
    for path in [
        ".",
        "noxfile.py",
        "pyproject.toml",
        "python",
        "python/mqt/demo/_old.pyi",
    ] {
        let out = check(root, &["--select", "BIND104", "--json", path], 0);
        let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
        let found = parsed["diagnostics"].as_array().unwrap();
        assert_eq!(found.len(), 1);
        assert!(
            found[0]["message"]
                .as_str()
                .unwrap()
                .contains("mqt.demo._native")
        );
        assert_eq!(parsed["inputs"].as_array().unwrap().len(), 4);
    }
    fs::write(
        root.join("mqt-checks.toml"),
        "[per-file-ignores]\n'noxfile.py'=['BIND104']",
    )
    .unwrap();
    assert!(check(root, &["--select", "BIND104", "--show-plan"], 0).contains("\"inputs\": []"));
}

#[test]
fn shadowed_patterns_require_a_literal_nox_reference_and_review() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let script = root.join("noxfile.py");
    let path = "bindings/sub/patterns.txt";
    fs::create_dir_all(root.join("bindings/sub")).unwrap();
    let first = "demo\\.π$:\r\n    def π() -> str: ...\r\n\r\n";
    let last = "demo\\.π$:\r\n    def π() -> int: ...\r\n";
    let distinct = "demo\\.π$|bar:\r\n    pass";
    let source = format!("{first}{last}{last}{distinct}");
    fs::write(root.join(path), &source).unwrap();
    fs::write(root.join("bindings/other.txt"), &source).unwrap();
    let call =
        |args: &str| format!("mqt.nox.stubs(session, modules=['demo'], stubgen_args={args})\n");
    fs::write(&script, call("args")).unwrap();
    check(root, &["--select", "BIND105", path], 0);
    for args in [
        "['--pattern-file', # file\n'./bindings/sub/patterns.txt']",
        "('-p', 'bindings/sub/patterns.txt')",
        "['--pattern-file=bindings/sub/patterns.txt']",
        "['-pbindings/sub/patterns.txt']",
    ] {
        fs::write(&script, call(args)).unwrap();
        let result = check(
            root,
            &["--select", "BIND105", "--fix", "--json", "noxfile.py"],
            1,
        );
        let report: serde_json::Value = serde_json::from_str(&result).unwrap();
        let issues = report["diagnostics"].as_array().unwrap();
        assert_eq!(issues.len(), 2);
        for issue in issues {
            assert_eq!(issue["related"]["line"], 1);
            assert_eq!(issue["primary"]["path"], path);
        }
        assert_eq!(fs::read_to_string(root.join(path)).unwrap(), source);
    }
    let apply = [
        "--select",
        "BIND105",
        "--fix",
        "--allow-migration",
        "BIND105",
        path,
    ];
    check(root, &apply, 0);
    assert_eq!(
        fs::read_to_string(root.join(path)).unwrap(),
        format!("{first}{distinct}")
    );
    assert_eq!(
        fs::read_to_string(root.join("bindings/other.txt")).unwrap(),
        source
    );
    check(root, &["--select", "BIND105", "--strict"], 0);

    let mixed = format!("{first}{last}    line\rthird:\n    pass");
    fs::write(root.join(path), &mixed).unwrap();
    check(root, &apply, 0);
    assert_eq!(fs::read_to_string(root.join(path)).unwrap(), mixed);

    let commented = format!("{first}{last}# retained\n{distinct}");
    fs::write(root.join(path), &commented).unwrap();
    check(root, &apply, 1);
    assert_eq!(fs::read_to_string(root.join(path)).unwrap(), commented);
    fs::write(
        root.join("mqt-checks.toml"),
        "[per-file-ignores]\n'noxfile.py' = ['BIND105']",
    )
    .unwrap();
    check(root, &apply, 0);
}

#[test]
fn stub_output_migration_only_replaces_an_unambiguous_directory_keyword() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("noxfile.py");
    let source = r#"mqt.nox.stubs(s, stubgen_args=('--output-dir=generated/π',))
mqt.nox.stubs(s, stubgen_args=['--output-file', 'a.pyi'])
mqt.nox.stubs(s, stubgen_args=['-oother.pyi'])
mqt.nox.stubs(s, output_dir=None, stubgen_args=['-Oelsewhere'])
mqt.nox.stubs(s, stubgen_args=['-O', # keep
    'generated'])
mqt.nox.stubs(s, stubgen_args=['-O', 'generated', '-q'])
mqt.nox.stubs(s, stubgen_args=['-O../shared'])
mqt.nox.stubs(s, stubgen_args=['-O', directory], **opts)
mqt.nox.stubs(s, stubgen_args=['--pattern-file', 'bindings/options.txt'])
other.stubs(s, stubgen_args=['-O', 'ignored'])
"#;
    fs::write(&path, source).unwrap();
    let report: serde_json::Value = serde_json::from_str(&check(
        dir.path(),
        &[
            "--select",
            "BIND106",
            "--fix",
            "--allow-migration",
            "BIND106",
            "--json",
        ],
        1,
    ))
    .unwrap();
    let issues = report["diagnostics"].as_array().unwrap();
    assert_eq!(issues.len(), 7);
    assert!(issues.iter().all(|i| i["replacement"].is_null()));
    assert_eq!(issues[2]["related"]["line"], 4);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        source.replace(
            "stubgen_args=('--output-dir=generated/π',)",
            r#"output_dir="generated/π""#
        )
    );
}

#[test]
fn moved_pattern_files_need_one_reference_and_one_candidate() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let script = root.join("noxfile.py");
    let path = "bindings/π/patterns.txt";
    fs::create_dir_all(root.join("bindings/π")).unwrap();
    // Only the path is needed for BIND107.
    fs::write(root.join(path), [0xff]).unwrap();
    let before =
        "mqt.nox.stubs(s, modules=['mod'], stubgen_args=('-p=bindings/old/patterns.txt',))\r\n";
    fs::write(&script, before).unwrap();
    let run = |file: &str| {
        let out = check(
            root,
            &[
                "--select",
                "BIND107",
                "--json",
                "--strict",
                "--fix",
                "--allow-migration",
                "BIND107",
                file,
            ],
            0,
        );
        serde_json::from_str::<serde_json::Value>(&out).unwrap()
    };
    fs::write(root.join("bindings/patterns.txt"), "").unwrap();
    let report = run(path);
    assert_eq!(report["diagnostics"][0]["code"], "BIND107");
    assert!(report["diagnostics"][0]["replacement"].is_null());
    assert_eq!(fs::read_to_string(&script).unwrap(), before);
    fs::remove_file(root.join("bindings/patterns.txt")).unwrap();
    fs::write(
        &script,
        before.replace("',)", "', '-p', 'bindings/π/patterns.txt')"),
    )
    .unwrap();
    assert!(run(".")["diagnostics"][0]["replacement"].is_null());
    fs::write(&script, before).unwrap();
    assert_eq!(
        run("bindings")["changed"],
        serde_json::json!(["noxfile.py"])
    );
    assert_eq!(
        fs::read_to_string(&script).unwrap(),
        before.replace("bindings/old/patterns.txt", path)
    );
    assert_eq!(run("noxfile.py")["diagnostics"], serde_json::json!([]));
}

#[test]
fn recheck_names_a_newly_exposed_rule_and_keeps_both_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source =
        "mqt.nox.stubs(s, modules=['mod'], stubgen_args=['-p','bindings/old/rules.txt'])\n";
    let rules = "item:\n    first\nitem:\n    second\n";
    let script = root.join("noxfile.py");
    let path = root.join("bindings/rules.txt");
    fs::create_dir(root.join("bindings")).unwrap();
    fs::write(&script, source).unwrap();
    fs::write(&path, rules).unwrap();
    let mut cli = std::process::Command::new(env!("CARGO_BIN_EXE_mqt-checks"));
    cli.current_dir(root).args([
        "check",
        "--select",
        "BIND105,BIND107",
        "--fix",
        "--allow-migration",
        "BIND107",
    ]);
    let blocked = cli.output().unwrap();
    assert_eq!(blocked.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("BIND105 at bindings/rules.txt:3:1"));
    assert_eq!(fs::read_to_string(&script).unwrap(), source);
    assert_eq!(fs::read_to_string(&path).unwrap(), rules);
    assert!(
        cli.args(["--allow-migration", "BIND105"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(
        fs::read_to_string(&script).unwrap(),
        source.replace("/old/", "/")
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "item:\n    first\n");
}
