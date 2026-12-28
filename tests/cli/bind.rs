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
