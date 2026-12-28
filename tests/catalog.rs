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

use mqt_checks::rules::{Fix, RULES};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Component, Path},
    process::Command,
};

fn examples(section: &str) -> impl Iterator<Item = (&str, &str)> {
    section.split("```").skip(1).step_by(2).map(|block| {
        let (language, source) = block.split_once('\n').unwrap();
        let path = match language {
            "yaml" => ".github/workflows/ci.yml",
            "cmake" => "cmake/ExternalDependencies.cmake",
            "dockerfile" => ".devcontainer/Dockerfile",
            "cpp" => "src/example.cpp",
            "markdown" => "CHANGELOG.md",
            "python" => "noxfile.py",
            "pyi" => "python/mqt/demo/_native.pyi",
            "toml" => "pyproject.toml",
            "rst" => "docs/api.rst",
            _ => {
                let (_, path) = language
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("unknown example language {language}"));
                assert!(
                    Path::new(path)
                        .components()
                        .all(|c| matches!(c, Component::Normal(_)))
                );
                path
            }
        };
        (path, source)
    })
}

fn report(cli: &mut Command) -> Value {
    let output = cli.output().unwrap();
    let report: Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{cli:?}: {output:?}"));
    let error = report["diagnostics"][0]["severity"] == "error";
    assert_eq!(
        output.status.code(),
        Some(i32::from(error)),
        "{cli:?}: {output:?}"
    );
    assert_eq!(report["skipped"], json!([]));
    report
}

/// Run the published examples through discovery, diagnostics and the real editor.
#[test]
fn rule_pages_match_the_executable() {
    let mut codes = BTreeSet::new();
    let mut names = BTreeSet::new();
    for rule in RULES {
        let code = rule.code;
        assert!(codes.insert(code) && names.insert(rule.name));
        assert!(
            rule.explanation
                .starts_with(&format!("# {code} · {}\n", rule.name))
        );
        let (_, page) = rule.explanation.split_once("\n## Example\n").unwrap();
        let (before, after) = page.split_once("\n## Correction\n").unwrap();
        let dir = tempfile::tempdir().unwrap();
        for (path, source) in examples(before) {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, source).unwrap();
        }
        let [(path, corrected)] = examples(after).collect::<Vec<_>>().try_into().unwrap();
        let mut cli = Command::new(env!("CARGO_BIN_EXE_mqt-checks"));
        cli.current_dir(dir.path()).args([
            "check",
            "--strict",
            "--isolated",
            "--json",
            "--select",
            code,
        ]);
        let result = report(&mut cli);
        let found = result["diagnostics"].as_array().unwrap();
        assert_eq!(found.len(), 1, "{code}: {result}");
        assert_eq!(found[0]["code"], code);
        // A manual correction can change the related declaration in another file.
        if rule.fix == Fix::None && found[0]["primary"]["path"] != path {
            assert_eq!(found[0]["related"]["path"], path, "{code}");
        } else {
            assert_eq!(found[0]["primary"]["path"], path, "{code}");
        }
        assert_eq!(found[0]["replacement"].is_null(), rule.fix == Fix::None);
        let file = dir.path().join(path);
        if rule.fix == Fix::None {
            fs::write(&file, corrected).unwrap();
        } else {
            cli.arg("--fix");
            if rule.fix == Fix::Migration {
                cli.args(["--allow-migration", code]);
            }
        }
        let result = report(&mut cli);
        assert_eq!(result["diagnostics"], json!([]), "{code}");
        assert_eq!(fs::read_to_string(file).unwrap(), corrected, "{code}");
        let changed = if rule.fix == Fix::None {
            json!([])
        } else {
            json!([path])
        };
        assert_eq!(result["changed"], changed, "{code}");
    }
}

#[test]
fn each_rule_is_linked_and_has_one_attributed_changelog_entry() {
    let changelog = include_str!("../CHANGELOG.md");
    for rule in RULES {
        let prefix = format!("**[{}]** · `{}` · {}", rule.code, rule.name, rule.fix);
        let entries = changelog
            .split("\n### New rules\n")
            .skip(1)
            .flat_map(|section| section.split("\n#").next().unwrap().split("\n- "))
            .filter(|entry| entry.starts_with(&prefix))
            .collect::<Vec<_>>();
        assert_eq!(entries.len(), 1, "{prefix}");
        assert!(
            entries[0].contains("([**@"),
            "Missing author for {}",
            rule.code
        );
        assert!(
            include_str!("../docs/usage.md").contains(&format!("[{0}](rules/{0}.md)", rule.code))
        );
        assert!(changelog.contains(&format!("[{0}]: docs/rules/{0}.md", rule.code)));
    }
}
