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

use super::{assert_contains, check, check_json, migrate_in_both_orders};
use std::fs;

#[test]
fn nox101_related_spans_without_executing_or_rewriting_python() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("noxfile.py");
    let source = concat!(
        "raise RuntimeError('do not run me')\n",
        "# mqt.nox.tests(session)\n",
        "mqt.nox.tests(session, groups=['test_runner'])\n",
        "mqt.nox.tests(session, groups=dynamic)\n",
        "mqt.nox.tests(session, build_isolation=False)\n",
    );
    fs::write(&path, source).unwrap();
    fs::write(
        dir.path().join("pyproject.toml"),
        "[dependency-groups]\ntest-runner=[]\n",
    )
    .unwrap();
    let report = check_json(dir.path(), &["--select", "NOX101", "pyproject.toml"], 1);
    assert_eq!(report["skipped"].as_array().unwrap().len(), 1);
    let data = &report["diagnostics"];
    assert_eq!(data.as_array().unwrap().len(), 2);
    assert_eq!(data[0]["related"]["path"], "pyproject.toml");
    assert_eq!(data[0]["primary"]["line"], 5);
    assert_contains(&data[0]["message"], "`test`");
    assert_contains(&data[1]["message"], "`build`");
    check(
        dir.path(),
        &["--select", "NOX101", "--fix", "noxfile.py"],
        1,
    );
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn moving_an_unchanged_dynamic_call_preserves_the_skip() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let script = root.join("noxfile.py");
    fs::write(
        root.join("pyproject.toml"),
        "[dependency-groups]\nbuild=[]\n",
    )
    .unwrap();
    let source = concat!(
        "mqt.nox.stubs(s, modules=['m'], stubgen_args=[\n    '-O', 'generated',\n])\n",
        "mqt.nox.tests(s, groups=names, pytest_args='x')\n",
    );
    fs::write(&script, source).unwrap();
    let rules = "BIND106,NOX101,NOX106";
    let args = [
        "--select",
        rules,
        "--fix",
        "--allow-migration",
        "BIND106,NOX106",
    ];
    let strict = check_json(root, &[&args[..], &["--strict"]].concat(), 2);
    assert_eq!(
        strict["skipped"],
        serde_json::json!(["NOX101 dynamic call at noxfile.py:4"])
    );
    check(root, &["--select", rules, "--diff"], 1);
    assert_eq!(fs::read_to_string(&script).unwrap(), source);
    let after = check_json(root, &args, 0);
    assert_eq!(
        after["skipped"],
        serde_json::json!(["NOX101 dynamic call at noxfile.py:2"])
    );
    assert_eq!(
        fs::read_to_string(&script).unwrap(),
        concat!(
            "mqt.nox.stubs(s, modules=['m'], output_dir=\"generated\")\n",
            "mqt.nox.tests(s, groups=names, pytest_args=['x'])\n",
        )
    );
    let nested = "mqt.nox.tests(s, groups=mqt.nox.utils.install(s, install_args='--frozen'))";
    fs::write(&script, nested).unwrap();
    super::check_error(root, &args, "edits changed the skipped inputs");
    assert_eq!(fs::read_to_string(script).unwrap(), nested);
}

#[test]
fn nox102_checks_script_metadata_and_top_level_imports_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let nox = root.join("noxfile.py");
    fs::write(root.join("pyproject.toml"), "invalid = [").unwrap();
    let args = ["--isolated", "--select", "NOX102", "--strict", "noxfile.py"];
    let script = "# /// script\r\n# dependencies = ['mqt-nox-extra'] # mqt-nox\r\n# ///\r\n";
    for import in [
        "import os, mqt.nox as nx",
        "from mqt . nox . utils import helper",
        "from mqt import (nox as nx,)",
    ] {
        let source = format!("{script}{import}\nimport mqt.nox\n");
        fs::write(&nox, &source).unwrap();
        let report = check_json(root, &args, 1);
        assert_eq!(report["inputs"], serde_json::json!(["noxfile.py"]));
        let findings = report["diagnostics"].as_array().unwrap();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["primary"]["line"], 4);
        assert_eq!(findings[0]["related"]["line"], 1);
        fs::write(&nox, source.replace("mqt-nox-extra", "MqT._Nox[test]~=1.1")).unwrap();
        check_json(root, &args, 0);
    }
    for source in [
        "import mqt.nox".to_owned(),
        format!("{script}if TYPE_CHECKING:\n    import mqt.nox"),
        format!("{script}import mqt.noxious\nfrom other import nox"),
        format!("'''\n{script}'''\nimport mqt.nox"),
        "# /// script\n# dependencies = []\nimport mqt.nox".to_owned(),
    ] {
        fs::write(&nox, source).unwrap();
        check_json(root, &args, 0);
    }
    fs::write(&nox, format!("{script}\n{script}import mqt.nox")).unwrap();
    super::check_error(root, &args, "Multiple script blocks");
    check(
        root,
        &["--isolated", "--select", "NOX102", "pyproject.toml"],
        0,
    );
}

#[test]
fn nox101_tracks_helper_defaults_and_explicit_groups() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = concat!(
        "mqt.nox.docs(s, build_isolation=False)\n",
        "mqt.nox.minimums(s)\n",
        "mqt.nox.qiskit(s)\n",
        "mqt.nox.stubs(s, modules=['mqt.example'])\n",
        "wrapper(mqt.nox.utils.install(s, groups=('test-runner',)))\n",
        "other.mqt.nox.docs(s)\n",
        "mqt.nox.tests_extra(s, groups=dynamic)\n",
        "mqt.nox.utils.install(s)\n",
        "other.docs(s, **kwargs)\n",
    );
    fs::write(root.join("noxfile.py"), source).unwrap();
    let report = check_json(root, &["--strict", "--select", "NOX101"], 1);
    let findings = report["diagnostics"].as_array().unwrap();
    assert_eq!(findings.len(), 6);
    for (finding, (text, group)) in findings.iter().zip([
        ("mqt.nox.docs", "docs"),
        ("False", "build"),
        ("mqt.nox.minimums", "test"),
        ("mqt.nox.qiskit", "test"),
        ("mqt.nox.stubs", "build"),
        ("test-runner", "test-runner"),
    ]) {
        let bytes = &finding["primary"]["bytes"];
        let range: std::ops::Range<usize> = serde_json::from_value(bytes.clone()).unwrap();
        assert_eq!(&source[range], text);
        assert!(
            finding["message"]
                .as_str()
                .unwrap()
                .ends_with(&format!("`{group}`"))
        );
    }
    fs::write(
        root.join("pyproject.toml"),
        "[dependency-groups]\nbuild=[]\ntest=[]\ndocs=[]\ntest_runner=[]\n",
    )
    .unwrap();
    check(
        root,
        &["--select", "NOX101", "--strict", "pyproject.toml"],
        0,
    );
}

#[test]
fn nox103_fixes_only_unambiguous_group_literals() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("noxfile.py");
    let source = concat!(
        "# π test_base\r\n",
        "mqt.nox.tests(s, groups=['test_base','unknown'], build_isolation=False)\r\n",
        "mqt.nox.utils.install(s, groups=(\"TEST...base\", 'AMBIGUOUS', '-INVALID'))\r\n",
        "mqt.nox.tests(s, groups=['build','test_base'])\r\n",
        "mqt.nox.docs(s)\r\n",
    );
    fs::write(&path, source).unwrap();
    fs::write(
        root.join("pyproject.toml"),
        "[dependency-groups]\nTest-Base=['pytest>=9.2']\nBUILD=['pytest>=9.2']\nDocs=[]\nambiguous=[]\nAmbiguous=[]\n-invalid=[]\n",
    )
    .unwrap();
    let preview = check(root, &["--select", "NOX103", "--diff", "pyproject.toml"], 1);
    assert!(preview.contains("Test-Base"));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let report = check_json(root, &["--select", "ALL", "--fix", "noxfile.py"], 1);
    let issues = report["diagnostics"].as_array().unwrap();
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0]["code"], "NOX101");
    assert_eq!(issues[1]["code"], "NOX108");
    assert_contains(&issues[1]["message"], "`Test-Base`");
    assert_eq!(report["changed"], serde_json::json!(["noxfile.py"]));
    let expected = source
        .replace("'build'", "'BUILD'")
        .replace("'test_base'", "'Test-Base'")
        .replace("TEST...base", "Test-Base");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    check(root, &["--select", "NOX103", "--fix"], 0);
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}

#[test]
fn nox104_migrates_only_an_older_dev_constraint_and_keeps_source_locations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let script = concat!(
        "# π\n# /// script\n# dependencies = [\n",
        "#   'mqt-nox~=1.10.0',\n# ]\n# ///\nimport mqt.nox\n"
    )
    .replace('\n', "\r\n");
    fs::write(root.join("noxfile.py"), &script).unwrap();
    let project = root.join("pyproject.toml");
    let source = "[dependency-groups]\nDev = ['MQT_Nox ~=1.9.4'] # old\n";
    fs::write(&project, source).unwrap();
    let report = check_json(root, &["--select", "NOX104", "--fix", "noxfile.py"], 1);
    let d = &report["diagnostics"][0];
    assert_eq!(
        d["related"]["bytes"]["start"],
        script.find("'mqt-nox").unwrap()
    );
    assert_eq!(d["primary"]["bytes"]["start"], source.find("~=").unwrap());
    assert_eq!(fs::read_to_string(&project).unwrap(), source);
    let migrate = [
        "--select",
        "NOX104",
        "--fix",
        "--allow-migration",
        "NOX104",
        "pyproject.toml",
    ];
    check(root, &migrate, 0);
    assert_eq!(
        fs::read_to_string(&project).unwrap(),
        source.replace("1.9.4", "1.10.0")
    );
    for spec in ["~=1.11.0", "~=0.9.0", "==1.9.*", r"~=1.9.\u0034"] {
        let proposal = source.replace("'", "\"").replace("~=1.9.4", spec);
        fs::write(&project, &proposal).unwrap();
        check(root, &migrate, 1);
        assert_eq!(fs::read_to_string(&project).unwrap(), proposal);
    }
    for spec in [
        "~=1.10.3",
        ">=1.0",
        "~=1.9.4; python_version < \"3.13\"",
        "~=1.9.4', 'mqt-nox~=1.8.0",
    ] {
        fs::write(&project, source.replace("~=1.9.4", spec)).unwrap();
        check(root, &migrate, 0);
    }
    assert_eq!(fs::read_to_string(root.join("noxfile.py")).unwrap(), script);
}

#[test]
fn nox_versions_require_a_modern_api_even_without_a_custom_groups_call() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join("noxfile.py");
    let project = root.join("pyproject.toml");
    let script = "# /// script\r\n# dependencies = [\r\n#   'MQT.Nox~=1.0.2', # π\r\n# ]\r\n# ///\r\nimport mqt.nox\r\n";
    let dev = "[dependency-groups]\nDev = ['mqt-nox~=1.0.2']\n";
    let codes = "NOX102,NOX104";
    let args = ["--select", codes, "--fix", "--allow-migration", codes];
    fs::write(&file, script).unwrap();
    fs::write(&project, dev).unwrap();
    let before = check_json(root, &["--select", codes, "--fix"], 1);
    assert_eq!(before["diagnostics"].as_array().unwrap().len(), 2);
    assert_eq!(before["diagnostics"][0]["primary"]["line"], 3);
    assert_eq!(before["changed"], serde_json::json!([]));
    check(root, &args, 0);
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        script.replace("1.0.2", "1.1.0")
    );
    assert_eq!(
        fs::read_to_string(&project).unwrap(),
        dev.replace("1.0.2", "1.1.0")
    );
    fs::remove_file(&file).unwrap();
    fs::write(&project, dev.replace("~=1.0.2", ">=1")).unwrap();
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&project).unwrap(),
        dev.replace("~=1.0.2", ">=1.1.0")
    );
    fs::remove_file(&project).unwrap();
    for (spec, status) in [
        ("~=1.11.0", 0),
        (">=1.2,<2", 0),
        ("==1.0.*", 1),
        ("~=0.9.4", 1),
        (">=1.0,<1.1", 1),
        ("~=1.0.2; python_version < \"3.13\"", 1),
    ] {
        let text = script.replace("~=1.0.2", spec);
        fs::write(&file, &text).unwrap();
        check(root, &args, status);
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
    }
}

#[test]
fn string_arguments_require_a_known_helper_and_an_unambiguous_token_for_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("noxfile.py");
    let source = r#"mqt.nox.tests(s, groups='test', extra_deps='qiskit~=2.5')
mqt.nox.utils.run_sphinx(s, sphinx_args="-b html")
mqt.nox.stubs(s, modules='demo', stubgen_args="--quiet")
mqt.nox.stubs(s, stubgen_args='-p=bindings/a.txt -p=bindings/b.txt')
mqt.nox.utils.install(s, install_args='\n')
mqt.nox.qiskit(s, pytest_args=options)
mqt.nox.docs(s, groups='unrelated', install_args=['--frozen'])
other.tests(s, pytest_args='--quiet')
"#;
    fs::write(&path, source).unwrap();
    let args = ["--select", "NOX106", "--fix", "--allow-migration", "NOX106"];
    let report = check_json(dir.path(), &args, 1);
    let remaining = report["diagnostics"].as_array().unwrap();
    assert_eq!(remaining.len(), 3);
    assert!(remaining.iter().all(|d| d["replacement"].is_null()));
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        source
            .replace("groups='test'", "groups=['test']")
            .replace("extra_deps='qiskit~=2.5'", "extra_deps=['qiskit~=2.5']")
            .replace("stubgen_args=\"--quiet\"", "stubgen_args=[\"--quiet\"]")
    );
}

#[test]
fn check_literal_session_arguments_before_wrapping_them() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let script = root.join("noxfile.py");
    fs::write(
        root.join("pyproject.toml"),
        "[project]\nname='mqt-demo'\n[project.optional-dependencies]\ngpu=[]\n[dependency-groups]\nTest-Base=['pytest']\n",
    )
    .unwrap();
    let source = "mqt.nox.tests(s, groups='test_base', install_args='--frozen')\n";
    fs::write(&script, source.repeat(2)).unwrap();
    let pending = check_json(root, &["--select", "NOX103,NOX106", "--fix"], 1);
    let diagnostics = pending["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 4);
    for [groups, args] in diagnostics.as_chunks::<2>().0 {
        assert_eq!(groups["replacement"], "['Test-Base']");
        assert_eq!(args["replacement"], "['--frozen']");
    }
    assert_eq!(
        fs::read_to_string(&script).unwrap(),
        source.replace("test_base", "Test-Base").repeat(2)
    );
    fs::write(&script, source).unwrap();
    let fix = [
        "--select",
        "NOX",
        "--strict",
        "--fix",
        "--allow-migration",
        "NOX106",
    ];
    let report = check_json(root, &fix, 1);
    let diagnostics = report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0]["code"], "NOX108");
    assert_eq!(
        fs::read_to_string(&script).unwrap(),
        "mqt.nox.tests(s, groups=['Test-Base'], install_args=['--frozen'])\n"
    );
    let source = "mqt.nox.tests(s, install_args='--group=gpu')\r\n";
    assert_eq!(
        migrate_in_both_orders(&script, source, "NOX106", "NOX107"),
        source.replace("'--group=gpu'", "['--extra=gpu']")
    );
}

#[test]
fn sync_group_checks_do_not_require_static_extras() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("noxfile.py");
    let source = "mqt.nox.docs(s, install_args=['--only-group=TEST_base', '--no-group', 'typo', '--extra=generated'])\n";
    for metadata in [
        "",
        "[project]\nname='sample'\ndynamic=['optional-dependencies']\n",
    ] {
        fs::write(
            dir.path().join("pyproject.toml"),
            format!("{metadata}[dependency-groups]\ntest-base=[]\n"),
        )
        .unwrap();
        fs::write(&script, source).unwrap();
        let report = check_json(
            dir.path(),
            &["--select", "NOX107", "--fix", "--allow-migration", "NOX107"],
            1,
        );
        assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
        assert_eq!(
            fs::read_to_string(&script).unwrap(),
            source.replace("TEST_base", "test-base")
        );
    }
}

#[test]
fn sync_selectors_require_local_names_and_an_unambiguous_flag_change() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("noxfile.py");
    let project = dir.path().join("pyproject.toml");
    let metadata = "[project]\nname='sample'\n[project.optional-dependencies]\ngpu_tools=[]\n[dependency-groups]\nbuild=[]\ndev=[]\n";
    fs::write(&project, metadata).unwrap();
    let source = r#"mqt.nox.tests(s, install_args=['--no-editable', '--extra=build'])
mqt.nox.utils.install(s, install_args=('--group', 'GPU-tools'))
mqt.nox.minimums(s, install_args=['--extra', 'unknown'])
mqt.nox.docs(s, install_args=['--all-extras', '--no-extra', 'build'])
mqt.nox.qiskit(s, install_args=['--group=build', '--extra=gpu.tools'])
mqt.nox.tests(s, install_args=['--project=other', '--group=other'])
mqt.nox.tests(s, install_args=['--extra', choose()])
mqt.nox.tests(s, pytest_args=['--group=unknown'])
other.tests(s, install_args=['--extra', 'build'])
mqt.nox.tests(s, install_args=['--extra', 'DEV'])
mqt.nox.minimums(s, install_args=['--extra=dev'])
"#;
    fs::write(&script, source).unwrap();
    let args = ["--select", "NOX107", "--fix", "pyproject.toml"];
    let diagnostics = check_json(dir.path(), &args, 1);
    assert_eq!(diagnostics["diagnostics"].as_array().unwrap().len(), 7);
    assert_eq!(fs::read_to_string(&script).unwrap(), source);
    check(
        dir.path(),
        &[
            "--select",
            "NOX107",
            "--fix",
            "--allow-migration",
            "NOX107",
            "noxfile.py",
        ],
        1,
    );
    assert_eq!(
        fs::read_to_string(&script).unwrap(),
        source
            .replace("--extra=build", "--group=build")
            .replace("--extra=dev", "--group=dev")
            .replace("'--group', 'GPU-tools'", "'--extra', 'gpu_tools'")
            .replace("--extra=gpu.tools", "--extra=gpu_tools")
    );
    fs::write(
        project,
        format!("{metadata}\n[tool.uv.workspace]\nmembers=['packages/*']"),
    )
    .unwrap();
    check_json(dir.path(), &args, 0);
}

#[test]
fn coverage_follows_selected_groups_and_reports_each_missing_plugin_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("pyproject.toml");
    let script = "mqt.nox.tests(s)
mqt.nox.minimums(s)
mqt.nox.qiskit(s)
mqt.nox.tests(s, groups=['fast', 'plugins'])
mqt.nox.tests(s, groups=['fast'], extra_deps=['pytest-cov'])
mqt.nox.tests(s, groups=['fast'], install_args=['--all-extras'])
mqt.nox.tests(s, groups=selected)
";
    fs::write(root.join("noxfile.py"), script).unwrap();
    let project = r#"[dependency-groups]
test = [{include-group = "test_base"}]
test-base = ["pytest>=9"]
fast = ["pytest"]
plugins = ["Pytest.Cov>=7.1"]
"#;
    let args = [
        "--select",
        "NOX108",
        "--strict",
        "--fix",
        "--allow-migration",
        "NOX108",
    ];
    fs::write(&path, project).unwrap();
    let issue = check_json(root, &["--select", "NOX108", "--fix"], 1);
    let issue = &issue["diagnostics"][0];
    assert_eq!(issue["primary"]["line"], 3);
    assert_eq!(
        issue["primary"]["bytes"]["start"],
        issue["primary"]["bytes"]["end"]
    );
    assert_eq!(issue["replacement"], r#", "pytest-cov>=7.1""#);
    check(root, &args, 0);
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        project.replace("\"pytest>=9\"", "\"pytest>=9\", \"pytest-cov>=7.1\"")
    );
    for manual in [
        project.replace("\"pytest>=9\"", "\"pytest>=9\", # reason\n"),
        project.replace(
            r#"{include-group = "test_base"}"#,
            r#""pytest; sys_platform == 'darwin'""#,
        ),
    ] {
        fs::write(&path, &manual).unwrap();
        let parsed = check_json(root, &args, 1);
        let issues = parsed["diagnostics"].as_array().unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0]["related"]["line"], 1);
        assert!(issues[0]["replacement"].is_null());
        assert_eq!(fs::read_to_string(&path).unwrap(), manual);
    }
    for provided in [
        project.replace("test_base", "plugins"),
        format!("[project]\ndependencies=['pytest-cov']\n{project}"),
    ] {
        fs::write(&path, provided).unwrap();
        let out = check_json(root, &args, 0);
        assert_eq!(out["diagnostics"], serde_json::json!([]));
    }
}

#[test]
fn shared_coverage_fix_prefers_an_unconditional_pytest_group() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join("pyproject.toml");
    let source = "[dependency-groups]\na=[\"pytest; os_name=='posix'\"]\nb=[\"pytest\"]\n";
    fs::write(&file, source).unwrap();
    fs::write(
        root.join("noxfile.py"),
        "mqt.nox.tests(s, groups=['a','b'])\nmqt.nox.tests(s, groups=['b'])\n",
    )
    .unwrap();
    check(
        root,
        &["--select", "NOX108", "--fix", "--allow-migration", "NOX108"],
        0,
    );
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        source.replace("[\"pytest\"]", "[\"pytest\", \"pytest-cov>=7.1\"]")
    );
}

#[test]
fn coverage_checks_install_options_that_cannot_provide_the_plugin() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = "[project]\nname='demo'\n[project.optional-dependencies]\nparser=['qasm']\n[dependency-groups]\ntest=['pytest']\n";
    fs::write(root.join("pyproject.toml"), project).unwrap();
    let file = root.join("noxfile.py");
    for (args, status) in [
        ("'--no-editable'", 1),
        ("'--all-extras'", 1),
        ("'--group=test-extra'", 0),
        ("custom", 0),
    ] {
        fs::write(&file, format!("mqt.nox.tests(s,install_args=[{args}])")).unwrap();
        check(root, &["--select", "NOX108"], status);
    }
    fs::write(
        root.join("pyproject.toml"),
        project.replace("'qasm'", "'pytest-cov'"),
    )
    .unwrap();
    fs::write(&file, "mqt.nox.tests(s,install_args=['--all-extras'])").unwrap();
    check(root, &["--select", "NOX108"], 0);
}

#[test]
fn interpreter_edits_keep_a_supported_version_and_skip_shared_non_test_lists() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("noxfile.py");
    fs::write(
        root.join("pyproject.toml"),
        "[project]\nrequires-python='>=3.11.5'\n",
    )
    .unwrap();
    let script = "VERSIONS = ['3.9', '3.10', '3.11']
@nox.session(python=VERSIONS)
def tests(s):
    mqt.nox.tests(s)
@nox.session(python=VERSIONS)
def minimums(s):
    mqt.nox.minimums(s)
";
    let args = [
        "--select",
        "NOX109",
        "--strict",
        "--fix",
        "--allow-migration",
        "NOX109",
    ];
    fs::write(&path, script).unwrap();
    check_json(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        script.replace("'3.9', '3.10', ", "")
    );
    for dynamic in [
        format!("{script}other = VERSIONS\n"),
        script.replace("'3.10'", "newest()"),
        script.replace("mqt.nox.tests(s)", "other.tests(s)"),
        script.replace("mqt.nox.tests(s)", "mqt.nox.tests(s, **options)"),
        script.replace("@nox.session", "VERSIONS.pop()\n@nox.session"),
    ] {
        fs::write(&path, &dynamic).unwrap();
        check_json(root, &args, 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), dynamic);
    }
    for (value, count) in [
        ("'3.10'", 1),
        ("['3.9', '3.10']", 2),
        ("('3.10', '3.12')", 1),
    ] {
        let manual = script.replace("['3.9', '3.10', '3.11']", value);
        fs::write(&path, &manual).unwrap();
        let parsed = check_json(root, &args, 1);
        assert_eq!(parsed["diagnostics"].as_array().unwrap().len(), count);
        assert_eq!(fs::read_to_string(&path).unwrap(), manual);
    }
}
