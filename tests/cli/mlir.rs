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

const TEST: &str = r#"TEST_F(Parse, Module) {
  auto ir = mlir::parseSourceString<mlir::ModuleOp>(R"mlir(
    module {}
  )mlir", compilerContext.get());
  ASSERT_TRUE(ir);
  ASSERT_TRUE(succeeded(verify(*ir)));
  ASSERT_TRUE(succeeded(qco::verifyLinearity(*ir)));
}"#;

#[test]
fn removes_only_the_immediate_verification_after_review() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.cpp");
    let source = TEST.replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let out = check(dir.path(), &["--select", "MLIR", "--fix", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["related"]["line"], 2);
    assert_eq!(found[0]["primary"]["line"], 6);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let expected = source.replace("  ASSERT_TRUE(succeeded(verify(*ir)));\r\n", "");
    for _ in 0..2 {
        check(
            dir.path(),
            &[
                "--select",
                "MLIR",
                "--fix",
                "--allow-migration",
                "MLIR101",
                "test.cpp",
            ],
            0,
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
}

#[test]
fn requires_the_default_parser_adjacent_assertions_and_the_same_module() {
    let dir = tempfile::tempdir().unwrap();
    let mut cases = String::new();
    for (from, to) in [
        (
            "compilerContext.get()",
            "mlir::ParserConfig(&context, false)",
        ),
        ("compilerContext.get()", "config.get()"),
        ("mlir::parseSourceString", "project::parseSourceString"),
        ("ASSERT_TRUE(ir);", "EXPECT_TRUE(ir);"),
        ("ASSERT_TRUE(ir);", "ASSERT_TRUE(ir);\n  mutate(*ir);"),
        (
            "ASSERT_TRUE(ir);",
            "ASSERT_TRUE(ir);\n  // Explain this check.",
        ),
        ("verify(*ir)", "verify(*other)"),
        ("verify(*ir)", "verify(*mlir::ir)"),
        ("verify(*ir)", "qco::verify(*ir)"),
        ("verify(*ir)));", "verify(*ir))); // Keep this check."),
        ("verify(*ir)));", "verify(*ir))); inspect(*ir);"),
        ("verify(*ir)", "verify(*ir, false)"),
    ] {
        assert!(TEST.contains(from));
        cases.push_str(&TEST.replace(from, to));
        cases.push('\n');
    }
    cases.push_str(&format!("const char *example = R\"cpp({TEST})cpp\";\n"));
    let path = dir.path().join("other.cc");
    fs::write(&path, &cases).unwrap();
    check(dir.path(), &["--select", "MLIR", "--diff"], 0);
    assert_eq!(fs::read_to_string(&path).unwrap(), cases);
}
