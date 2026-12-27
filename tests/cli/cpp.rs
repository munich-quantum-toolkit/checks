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
fn edits_only_comment_tokens_and_preserves_suppression_scope() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.cpp");
    let source = concat!(
        "auto s = R\"cpp(/// NOLINT (misc-include-cleaner))cpp\";\r\n",
        "/// Why NOLINTNEXTLINE (misc-include-cleaner) is risky.\r\n",
        "//// NOLINTNEXTLINE (misc-include-cleaner)\r\n",
        "/// NOLINTNEXTLINE \t(readability-identifier-naming, misc-include-cleaner) reason\r\n",
        "int π = 42; /* NOLINT (clang-analyzer-core.DivideZero) */\r\n",
        "auto t = \"// NOLINT\"; // NOLINT(*-qualified-auto)\r\n",
    );
    fs::write(&path, source).unwrap();
    let before = check(
        dir.path(),
        &["--select", "CPP", "--json", "test.cpp", "."],
        1,
    );
    let report: serde_json::Value = serde_json::from_str(&before).unwrap();
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 3);
    assert_eq!(found[0]["code"], "CPP103");
    assert_eq!(found[0]["primary"]["line"], 4);
    assert_eq!(found[1]["code"], "CPP102");
    assert_eq!(found[2]["primary"]["column"], 22);
    for _ in 0..2 {
        check(dir.path(), &["--select", "CPP", "--fix", "test.cpp"], 0);
        let expected = source
            .replace("/// NOLINTNEXTLINE \t(", "// NOLINTNEXTLINE(")
            .replace("/* NOLINT (", "/* NOLINT(");
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
}

#[test]
fn leaves_blanket_suppressions_and_regions_for_review() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file.h");
    let source = concat!(
        "// NOLINTBEGIN (misc-include-cleaner)\n",
        "// NOLINTNEXTLINE (*)\n",
        "void f(); // NOLINT: legacy\n",
        "void g(); // NOLINT (false-positive)\n",
        "void h(); // NOLINT(readability-*, *)\n",
        "// NOLINTEND (misc-include-cleaner)\n",
        "// NOLINTBEGIN(bugprone-*)\n",
        "// NOLINTEND(bugprone-*)\n",
        "/* NOLINTNEXTLINE */\n",
        "int n; // NOLINT(ms\n",
    );
    fs::write(&path, source).unwrap();
    let out = check(dir.path(), &["--select", "CPP", "--fix", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 7);
    assert!(
        found
            .iter()
            .all(|f| f["code"] == "CPP101" && f["replacement"].is_null())
    );
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn filters_generated_dependencies_and_ignored_paths() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("mqt-checks.toml"),
        "[per-file-ignores]\n'legacy.cu' = ['CPP']\n",
    )
    .unwrap();
    fs::create_dir(root.join("third_party")).unwrap();
    fs::write(root.join("third_party/upstream.h"), [0xff]).unwrap();
    fs::write(root.join("legacy.cu"), [0xff]).unwrap();
    fs::write(
        root.join("schema.inc"),
        "// Generated. Do not edit.\n// NOLINT\n",
    )
    .unwrap();
    fs::write(root.join("other.rs"), "// NOLINT\n").unwrap();
    check(
        root,
        &[
            "--select",
            "CPP",
            ".",
            "third_party/upstream.h",
            "legacy.cu",
        ],
        0,
    );
}
