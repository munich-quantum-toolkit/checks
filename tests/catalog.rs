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
    collections::{BTreeMap, BTreeSet},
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
    let diagnostics = report["diagnostics"].as_array().unwrap();
    for diagnostic in diagnostics {
        assert_eq!(diagnostic["severity"], "error", "{cli:?}");
    }
    assert_eq!(
        output.status.code(),
        Some(i32::from(!diagnostics.is_empty())),
        "{cli:?}"
    );
    assert_eq!(report["skipped"], json!([]));
    report
}

/// Run the published examples through discovery, diagnostics and the real editor.
#[test]
fn rule_pages_match_the_executable() {
    assert!(
        RULES.is_sorted_by(|a, b| a.code < b.code),
        "Keep unique rule codes in order"
    );
    let mut names = BTreeSet::new();
    for rule in RULES {
        let code = rule.code;
        assert!(
            names.insert(rule.name),
            "Duplicate rule name: {}",
            rule.name
        );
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
        assert_eq!(result["changed"], json!([]), "{code}");
        let found = result["diagnostics"].as_array().unwrap();
        match found.as_slice() {
            [_] => {}
            [a, b] if a["related"] == b["primary"] && b["related"] == a["primary"] => {}
            _ => panic!("Expected one finding or a linked pair for {code}: {result}"),
        }
        for issue in found {
            assert_eq!(issue["code"], code);
            assert_eq!(issue["replacement"].is_null(), rule.fix == Fix::None);
        }
        // A manual correction can change the related declaration in another file.
        if code == "DOC108" {
            let from = dir
                .path()
                .join(found[0]["primary"]["path"].as_str().unwrap());
            assert_eq!(from.with_extension("md"), dir.path().join(path));
            fs::rename(from, dir.path().join(path)).unwrap();
        } else if rule.fix == Fix::None && found[0]["primary"]["path"] != path {
            assert_eq!(found[0]["related"]["path"], path, "{code}");
        } else {
            assert_eq!(found[0]["primary"]["path"], path, "{code}");
        }
        let file = dir.path().join(path);
        if rule.fix == Fix::None {
            fs::write(&file, corrected).unwrap();
        } else {
            // Independently replay the public JSON edit that the offline review displays.
            let mut preview = fs::read_to_string(&file).unwrap();
            for issue in found.iter().rev() {
                assert_eq!(issue["primary"]["path"], path, "{code}");
                let bytes: std::ops::Range<usize> =
                    serde_json::from_value(issue["primary"]["bytes"].clone()).unwrap();
                preview.replace_range(bytes, issue["replacement"].as_str().unwrap());
            }
            assert_eq!(preview, corrected, "{code}");
            cli.arg("--fix");
            if rule.fix == Fix::Migration {
                // Refusing an unapproved migration leaves its report intact.
                assert_eq!(report(&mut cli), result, "{code}");
                cli.args(["--allow-migration", code]);
            }
            cli.arg(path);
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
    let version = format!("[{}]", env!("MQT_CHECKS_VERSION"));
    let links = changelog
        .split_once("<!-- Rule links (sorted by rule code) -->")
        .expect("Missing rule links")
        .1;
    assert!(links.lines().filter(|s| s.starts_with('[')).is_sorted());
    let mut introductions = BTreeMap::new();
    for (header, section) in changelog
        .split("\n## ")
        .filter_map(|s| s.split_once("\n### New rules\n"))
    {
        let current = header.starts_with("[Unreleased]") || header.starts_with(&version);
        let entries = section.split("\n#").next().unwrap();
        for entry in entries.split("\n- ").skip(1) {
            let Some((code, details)) = entry
                .strip_prefix("**[")
                .and_then(|s| s.split_once("]** · "))
            else {
                panic!("Invalid rule entry: {entry}");
            };
            assert!(
                entry.contains("([#") && entry.contains("([**@"),
                "Missing PR or author for {code}"
            );
            assert!(
                introductions.insert(code, (current, details)).is_none(),
                "Duplicate entry for {code}"
            );
        }
    }
    for rule in RULES {
        let Some((current, details)) = introductions.remove(rule.code) else {
            panic!("Missing introduction for {}", rule.code);
        };
        // Keep the original fix policy in historical releases.
        if current {
            let expected = format!("`{}` · {}", rule.name, rule.fix);
            assert!(
                details.starts_with(&expected),
                "{}: expected {expected}",
                rule.code
            );
        }
        assert!(
            include_str!("../docs/usage.md").contains(&format!("[{0}](rules/{0}.md)", rule.code))
        );
        assert!(links.contains(&format!("[{0}]: docs/rules/{0}.md", rule.code)));
    }
    for (code, (current, _)) in introductions {
        assert!(!current, "Unregistered rule {code}");
    }
}

fn release_labels(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter_map(|line| line.strip_prefix("## ["))
        .map(|heading| heading.split_once(']').unwrap().0)
}

#[test]
fn public_commands_pin_the_latest_release() {
    let release = release_labels(include_str!("../CHANGELOG.md"))
        .find(|label| label.starts_with(char::is_numeric))
        .unwrap();
    let version = env!("MQT_CHECKS_VERSION");
    assert!(
        version.contains(".dev") || version == release,
        "{version} vs {release}"
    );

    let readme = include_str!("../README.md");
    let usage = include_str!("../docs/usage.md")
        .split("- repo: ")
        .find(|repo| repo.starts_with("https://github.com/munich-quantum-toolkit/checks"))
        .unwrap();
    let hook = include_str!("../.pre-commit-hooks.yaml");
    for (text, prefix, marker) in [
        (hook, "entry: uvx mqt-checks", "@"),
        (readme, "uvx mqt-checks", "@"),
        (readme, "uv tool install mqt-checks", "=="),
        (usage, "rev: ", "v"),
    ] {
        let pins: BTreeSet<_> = text
            .lines()
            .filter_map(|line| line.trim().strip_prefix(prefix))
            .map(|rest| rest.split(' ').next().unwrap())
            .collect();
        let expected = format!("{marker}{release}");
        assert_eq!(pins, BTreeSet::from([expected.as_str()]), "{prefix}");
    }
}

// rumdl's MD052 ignores dotted shortcut labels such as [0.0.1].
#[test]
fn release_headings_link_to_a_definition() {
    for text in [
        include_str!("../CHANGELOG.md"),
        include_str!("../UPGRADING.md"),
    ] {
        let parser = pulldown_cmark::Parser::new(text);
        for label in release_labels(text) {
            assert!(
                parser.reference_definitions().get(label).is_some(),
                "Missing release link for [{label}]"
            );
        }
    }
}

#[test]
fn documented_rule_selections_work_on_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let current = include_str!("../UPGRADING.md")
        .split("\n## [")
        .nth(1)
        .unwrap();
    let pages = RULES.iter().map(|rule| rule.explanation).chain([
        include_str!("../README.md"),
        include_str!("../docs/usage.md"),
        include_str!("../docs/development.md"),
        current,
    ]);
    let mut invalid = Vec::new();
    for doc in pages {
        for event in pulldown_cmark::Parser::new(doc) {
            let pulldown_cmark::Event::Code(code) = event else {
                continue;
            };
            let args = code.strip_prefix("mqt-checks check ").unwrap_or(&code);
            if !args.starts_with("--")
                || !(args.contains("--allow-migration ") || args.contains("--select "))
            {
                continue;
            }
            let output = Command::new(env!("CARGO_BIN_EXE_mqt-checks"))
                .current_dir(dir.path())
                .arg("check")
                .args(args.split_ascii_whitespace())
                .output()
                .unwrap();
            if !output.status.success() {
                invalid.push(format!(
                    "{code}\n{}",
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
        }
    }
    assert!(invalid.is_empty(), "{}", invalid.join("\n"));
}
