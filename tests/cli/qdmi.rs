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
const GROUP: &str = r#"[project.entry-points."mqt.core.qdmi.manifests"]"#;

#[test]
fn migration_needs_a_single_confirmed_path() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pyproject.toml");
    let source = format!(
        "{GROUP}\r\ndemo = 'demo/qdmi' # π\r\n\r\n[tool.scikit-build.wheel]\r\ninstall-dir = 'demo/qdmi/data'\r\n"
    );
    fs::write(&file, &source).unwrap();
    check(dir.path(), &["--select", "QDMI", "--fix"], 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), source);
    let args = [
        "--select",
        "QDMI",
        "--fix",
        "--allow-migration",
        "QDMI101",
        "pyproject.toml",
    ];
    for _ in 0..2 {
        check(dir.path(), &args, 0);
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            source.replacen("demo/qdmi", "demo.qdmi", 1)
        );
    }
    let conditional =
        format!("{source}\n[[tool.scikit-build.overrides]]\nif.platform-system = 'win32'\n");
    fs::write(&file, &conditional).unwrap();
    check(dir.path(), &args, 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), conditional);
    for value in [
        "demo/qd",
        "demo.qdmi:load",
        "demo..qdmi",
        "demo-qdmi",
        "demo.2",
        "demo/../qdmi",
        "demo/qdmi'\nalt='demo",
    ] {
        let invalid = source.replacen("demo/qdmi", value, 1);
        fs::write(&file, &invalid).unwrap();
        check(dir.path(), &args, 1);
        assert_eq!(fs::read_to_string(&file).unwrap(), invalid);
    }
}

#[test]
fn compares_path_segments_and_reports_both_sources() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pyproject.toml");
    let source = format!(
        "{GROUP}\nchild='π.π.data'\nroot='π.π'\nalias='π.π'\nsibling='π.π2'\n[tool.scikit-build.wheel]\ninstall-dir='π/π'\n"
    );
    fs::write(&file, &source).unwrap();
    let output = check(dir.path(), &["--select", "QDMI", "--json", "--strict"], 0);
    let report: serde_json::Value = serde_json::from_str(&output).unwrap();
    let diagnostics = report["diagnostics"].as_array().unwrap();
    let rows: Vec<_> = diagnostics
        .iter()
        .map(|d| {
            (
                d["code"].as_str().unwrap(),
                d["primary"]["line"].as_u64().unwrap(),
                d["related"]["line"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [("QDMI103", 2, 3), ("QDMI103", 4, 3), ("QDMI102", 5, 7)]
    );
    for path in ["π", "π/data/../lib", "{wheel.platlib}/π", "/lib"] {
        fs::write(&file, source.replace("π/π", path)).unwrap();
        assert!(
            check(dir.path(), &["--select", "QDMI102", "--json"], 0).contains("\"diagnostics\":[]")
        );
    }
}
