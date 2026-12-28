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
    let result = check(
        dir.path(),
        &["--select", "NOX101", "--json", "pyproject.toml"],
        1,
    );
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(report["skipped"].as_array().unwrap().len(), 1);
    let data = &report["diagnostics"];
    assert_eq!(data.as_array().unwrap().len(), 2);
    assert_eq!(data[0]["related"]["path"], "pyproject.toml");
    assert_eq!(data[0]["primary"]["line"], 5);
    assert!(data[0]["message"].as_str().unwrap().contains("`test`"));
    assert!(data[1]["message"].as_str().unwrap().contains("`build`"));
    check(
        dir.path(),
        &["--select", "NOX101", "--fix", "noxfile.py"],
        1,
    );
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn nox102_checks_script_metadata_and_top_level_imports_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let nox = root.join("noxfile.py");
    fs::write(root.join("pyproject.toml"), "invalid = [").unwrap();
    let args = [
        "--isolated",
        "--select",
        "NOX102",
        "--strict",
        "--json",
        "noxfile.py",
    ];
    let script = "# /// script\r\n# dependencies = ['mqt-nox-extra'] # mqt-nox\r\n# ///\r\n";
    for import in [
        "import os, mqt.nox as nx",
        "from mqt . nox . utils import helper",
        "from mqt import (nox as nx,)",
    ] {
        let source = format!("{script}{import}\nimport mqt.nox\n");
        fs::write(&nox, &source).unwrap();
        let result = check(root, &args, 1);
        let report: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(report["inputs"], serde_json::json!(["noxfile.py"]));
        let findings = report["diagnostics"].as_array().unwrap();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["primary"]["line"], 4);
        assert_eq!(findings[0]["related"]["line"], 1);
        fs::write(&nox, source.replace("mqt-nox-extra", "MqT._Nox[test]~=1.1")).unwrap();
        check(root, &args, 0);
    }
    for source in [
        "import mqt.nox".to_owned(),
        format!("{script}if TYPE_CHECKING:\n    import mqt.nox"),
        format!("{script}import mqt.noxious\nfrom other import nox"),
        format!("'''\n{script}'''\nimport mqt.nox"),
        "# /// script\n# dependencies = []\nimport mqt.nox".to_owned(),
    ] {
        fs::write(&nox, source).unwrap();
        check(root, &args, 0);
    }
    fs::write(&nox, format!("{script}\n{script}import mqt.nox")).unwrap();
    check(root, &args, 2);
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
        "mqt.nox.utils.install(s, groups=('test-runner',))\n",
        "mqt.nox.utils.install(s)\n",
        "other.docs(s, **kwargs)\n",
    );
    fs::write(root.join("noxfile.py"), source).unwrap();
    let output = check(root, &["--strict", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&output).unwrap();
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
    check(root, &["--strict", "pyproject.toml"], 0);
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
        "mqt.nox.docs(s)\r\n",
    );
    fs::write(&path, source).unwrap();
    fs::write(
        root.join("pyproject.toml"),
        "[dependency-groups]\nTest-Base=[]\nBUILD=[]\nDocs=[]\nambiguous=[]\nAmbiguous=[]\n-invalid=[]\n",
    )
    .unwrap();
    let preview = check(root, &["--select", "NOX103", "--diff", "pyproject.toml"], 1);
    assert!(preview.contains("Test-Base"));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let output = check(
        root,
        &["--select", "ALL", "--fix", "--json", "noxfile.py"],
        1,
    );
    let report: serde_json::Value = serde_json::from_str(&output).unwrap();
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(report["diagnostics"][0]["code"], "NOX101");
    let expected = source
        .replace("'test_base'", "'Test-Base'")
        .replace("TEST...base", "Test-Base");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    check(root, &["--select", "NOX103", "--fix"], 0);
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}
