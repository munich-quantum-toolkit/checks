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

use super::{check, check_json};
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
        "// NOLINTNEXTLINE(misc-include-cleaner)\r\n",
        "/// NOLINT(misc-include-cleaner) paired with a later NOLINT\r\n",
        "auto t = \"// NOLINT\"; // NOLINT(*-qualified-auto)\r\n",
    );
    fs::write(&path, source).unwrap();
    let report = check_json(dir.path(), &["--select", "CPP", "test.cpp", "."], 1);
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 4);
    assert_eq!(found[0]["code"], "CPP103");
    assert_eq!(found[0]["primary"]["line"], 4);
    assert_eq!(found[1]["code"], "CPP102");
    assert_eq!(found[2]["primary"]["column"], 22);
    assert_eq!(found[3]["code"], "CPP103");
    for _ in 0..2 {
        check(dir.path(), &["--select", "CPP", "--fix", "test.cpp"], 0);
        let expected = source
            .replace("/// NOLINTNEXTLINE \t(", "// NOLINTNEXTLINE(")
            .replace("/// NOLINT(", "// NOLINT(")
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
    let report = check_json(dir.path(), &["--select", "CPP", "--fix"], 1);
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

#[test]
fn diagnoses_only_literal_include_paths() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    let source = r#"#include "data/../header.hpp"
# include <../lib.h>
#include "..\utils.h"
#include <gtest/gtest.h>
#include "gmock/gmock.h"
#include "gtest/gtest_prod.h"
#include "file..h"
#define HEADER "../header.hpp"
#include HEADER
// #include "gtest/gtest.h"
auto literal = R"(
#include "../fixture.h"
)";
"#;
    fs::write(root.join("src/file.cpp"), source).unwrap();
    let parsed = check_json(root, &["--select", "CPP", "--fix"], 1);
    let positions: Vec<_> = parsed["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["code"].as_str().unwrap(),
                d["primary"]["line"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        positions,
        [
            ("CPP104", 1),
            ("CPP104", 2),
            ("CPP104", 3),
            ("CPP105", 4),
            ("CPP105", 5)
        ]
    );
    for name in [
        "tests/main.cpp",
        "src/tests/main.cpp",
        "bindings/test_api.cpp",
        "src/logic_test.cpp",
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, source).unwrap();
        check(root, &["--select", "CPP105", name], 0);
    }
}

#[test]
fn include_prefix_preserves_comment_and_continuation_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("example.cpp");
    fs::write(&path, "/** File. */\n#include \"../a.h\"\nint i;\n").unwrap();
    let report = check_json(dir.path(), &["--select", "CPP"], 1);
    assert_eq!(report["diagnostics"][0]["code"], "CPP106");
    assert_eq!(report["diagnostics"][1]["code"], "CPP104");

    fs::write(&path, "#include \\\n  \"../a.h\"\nint i;\n").unwrap();
    check(dir.path(), &["--select", "CPP104"], 1);

    let hidden =
        "#define F(x) /* Example\n#include \"../a.h\"\n// NOLINT (misc-include-cleaner)\n*/\n";
    fs::write(&path, hidden).unwrap();
    check(dir.path(), &["--select", "CPP", "--fix"], 0);
    assert_eq!(fs::read_to_string(path).unwrap(), hidden);
}

#[test]
fn qiskit_migration_leaves_local_headers_macros_and_comments_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("adapter.h");
    let source = r#"#include "Qiskit.h"
# include "qiskit.h" // π
#include "qiskit/funcs_py.h"
#include "qiskit/complex.h"
#include "qiskit/funcs_py_generated.h"
#include_next "qiskit.h"
#define API "qiskit.h"
#include API
/* #include "qiskit.h" */
// hidden??/
  #include "qiskit.h"
#include extra "qiskit.h"
#include "qiskit.h" // EOF"#
        .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    check(dir.path(), &["--select", "QISKIT", "--fix"], 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let expected = source
        .replace("\"qiskit.h\" //", "<qiskit.h> //")
        .replace("\"qiskit/funcs_py.h\"", "<qiskit/funcs_py.h>");
    for _ in 0..2 {
        check(
            dir.path(),
            &[
                "--select",
                "QISKIT",
                "--fix",
                "--allow-migration",
                "QISKIT101",
            ],
            0,
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
}

#[test]
fn recognizes_doxygen_openers_without_requiring_a_space() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("docs.hpp");
    let args = ["--select", "CPP106", "--fix", "--allow-migration", "CPP106"];
    fs::write(
        &path,
        "//////////\n/**Size.\n * @return Number of wires.\n */\nint size();\n",
    )
    .unwrap();
    check(dir.path(), &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "//////////\n/// Size.\n/// @return Number of wires.\nint size();\n"
    );
    for original in [
        "/*!Size. More details. */\nint size();\n",
        "/// Title.\n//////////\n/**Size. */\nint size();\n",
        "//// Title ////\n/**Size. */\nint size();\n",
    ] {
        fs::write(&path, original).unwrap();
        check(dir.path(), &args, 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
    fs::write(
        path,
        "/***** Banner *****/\n/**/\n/**< Previous */\n/*!< Previous */\n",
    )
    .unwrap();
    check(dir.path(), &["--select", "CPP106"], 0);
}

#[test]
fn migrate_standalone_doc_blocks_without_absorbing_tokens_or_neighboring_docs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("docs.hpp");
    let source = r#"#define MAKE_VALUE \
  /** @brief Kept in a macro. */ \
  int value;
const char* text=R"(
/** @brief A string. */
)";
/** @brief Inline. */ int result;
/** @brief Escaped newline. \
 * Continuation.
 */
struct S {
  /**
   * @brief Fetch π.
   *
   *     sample();
   * @return The value.
   */
  int fetch();
  /** \brief A single summary. */
  int count;
  /** A description, not necessarily a summary. */
  int n;
  /** @brief One. Two. */
  int multi;
  /** @brief One? Two! */
  int other;
  /** A wrapped
     description. */
  int count2;
  /** Uneven
       indentation. */
  int skipped;
  /** @verbatim
   * +----+
   * @endverbatim
   */
  int diagram;
  int width; ///< Previous member.
  /** @brief Height. */
  int height;
  /** @name Operators
   * @brief Combine values.
   */
  ///@{
  int next;
  ///@}

  /** @brief Build from a value. */
  S(int n); // NOLINT(google-explicit-constructor)
  /// NOLINT(readability-magic-numbers)
  /** @brief Separate. */
  int last;
};
"#;
    let crlf = |s: &str| s.replace('\n', "\r\n");
    fs::write(&path, crlf(source)).unwrap();
    let args = ["--select", "CPP", "--fix", "--allow-migration", "CPP106"];
    let report = check_json(dir.path(), &args, 1);
    let findings = report["diagnostics"].as_array().unwrap();
    assert_eq!(findings.len(), 3);
    assert!(
        findings
            .iter()
            .all(|d| d["code"] == "CPP106" && d["replacement"].is_null())
    );
    let updated = source
        .replace(
            "  /**\n   * @brief Fetch π.\n   *\n   *     sample();\n   * @return The value.\n   */",
            "  /// @brief Fetch π.\n  ///\n  ///     sample();\n  /// @return The value.",
        )
        .replace(
            r"/** \brief A single summary. */",
            r"/// \brief A single summary.",
        )
        .replace(
            "/** A description, not necessarily a summary. */",
            "/// A description, not necessarily a summary.\n  ///",
        )
        .replace("/** @brief One. Two. */", "/// @brief One. Two.\n  ///")
        .replace("/** @brief One? Two! */", "/// @brief One? Two!\n  ///")
        .replace(
            "/** A wrapped\n     description. */",
            "/// A wrapped\n  /// description.",
        )
        .replace("  /** @brief Height. */", "\n  /// @brief Height.")
        .replace(
            "/** @name Operators\n   * @brief Combine values.\n   */",
            "/// @name Operators\n  /// @brief Combine values.",
        )
        .replace(
            "/** @brief Build from a value. */",
            "/// @brief Build from a value.",
        )
        .replace("/// NOLINT", "// NOLINT");
    assert_eq!(fs::read_to_string(&path).unwrap(), crlf(&updated));
    let again = check_json(dir.path(), &args, 1);
    assert_eq!(again["changed"], serde_json::json!([]));
}

#[test]
fn respects_raw_strings_and_checks_code_after_the_last_block_marker() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.cpp");
    let source = r#"auto example = R"doc(
/** @brief A string. */
)doc";
// NOLINT (readability-magic-numbers)
int value = 42;
"#;
    fs::write(&path, source).unwrap();
    check(dir.path(), &["--select", "CPP106"], 0);
    check(dir.path(), &["--select", "CPP", "--fix"], 0);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        source.replace("NOLINT (", "NOLINT(")
    );
}

#[test]
fn qiskit_checks_distinct_consumers_before_aligning_python_tests() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("SupportedVersions.inc");
    let source = r#"// π
MQT_QISKIT_VERSION(5, 0, 2.5.0, ">=2.5.0,<2.6.0")
MQT_QISKIT_VERSION(6, 1, 2.6.1, ">=2.6.0,<3.0.0")
MQT_QISKIT_VERSION(7, 0, 2.7.1, ">=2.7.2,<3.0.0")
MQT_QISKIT_VERSION(8, 0, 2.8.0, ">=2.8.1,<3.0.0")
MQT_QISKIT_VERSION(8, 1, 2.8.1, ">=2.8.1,<3.0.0")
MQT_QISKIT_VERSION(9, 0, 2.9.0, ">=2.9.1,!=2.9.2,<3.0.0")
MQT_QISKIT_VERSION(256, 0, 2.256.0, ">=2.256.0,<3.0.0")
MQT_QISKIT_VERSION(10, 01, 2.10.01, ">=2.10.0,<3.0.0")
/*
MQT_QISKIT_VERSION(6, 0, 2.5.0, ">=2.5.0,<3.0.0")
*/
const char *literal = R"q(
MQT_QISKIT_VERSION(6, 0, 2.5.0, ">=2.5.0,<3.0.0")
)q";
"#
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let parsed = check_json(dir.path(), &["--select", "QISKIT", "--fix"], 1);
    let issues = parsed["diagnostics"].as_array().unwrap();
    let found: Vec<_> = issues
        .iter()
        .map(|f| {
            (
                f["code"].as_str().unwrap(),
                f["primary"]["line"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("QISKIT104", 3),
            ("QISKIT102", 4),
            ("QISKIT103", 6),
            ("QISKIT102", 8),
            ("QISKIT102", 9)
        ]
    );
    assert_eq!(issues[2]["related"]["line"], 5);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    check(
        dir.path(),
        &[
            "--select",
            "QISKIT",
            "--fix",
            "--allow-migration",
            "QISKIT104",
        ],
        1,
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace(">=2.6.0", ">=2.6.1")
    );
    check(dir.path(), &["--select", "QISKIT104", "--strict"], 0);
}

#[test]
fn qiskit_declarations_and_tables_must_share_a_branch_to_move() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("adapter.h");
    let table = "#include <qiskit/funcs.h>\r\n";
    let api = "#include <qiskit.h> // π declarations\r\n";
    let apply = |input: &str, status| {
        fs::write(&file, input).unwrap();
        check_json(
            dir.path(),
            &[
                "--select",
                "QISKIT105",
                "--fix",
                "--allow-migration",
                "QISKIT105",
            ],
            status,
        )
    };
    let allowed = apply(&format!("{table}{api}"), 0);
    assert_eq!(allowed["changed"], serde_json::json!(["adapter.h"]));
    assert_eq!(fs::read_to_string(&file).unwrap(), format!("{api}{table}"));
    let padded = "#include <qiskit/funcs.h>\t";
    apply(&format!("{padded}\r\n{}", api.trim_end()), 0);
    assert_eq!(fs::read_to_string(&file).unwrap(), format!("{api}{padded}"));
    let separate = format!("#if A\r\n{table}#else\r\n{api}#endif\r\n");
    assert_eq!(apply(&separate, 0)["diagnostics"], serde_json::json!([]));
    for input in [
        format!("{table}// API\r\n{api}"),
        format!("// NOLINTNEXTLINE\r\n{table}{api}"),
        format!("// hidden\\ \r\n{table}{api}"),
        format!("{table}#include <qiskit.h> // splice\\ \r\n"),
        format!("#if A\r\n{table}{api}"),
        format!("#if A\r\n#if B\r\n{table}{api}"),
    ] {
        let issue = &apply(&input, 1)["diagnostics"][0];
        assert_eq!(issue["code"], "QISKIT105");
        assert!(issue["replacement"].is_null());
        assert_eq!(issue["related"]["line"], input.lines().count());
        assert_eq!(fs::read_to_string(&file).unwrap(), input);
    }
}

#[test]
fn restores_explicit_colon_lists_without_inferring_a_scope() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file.cpp");
    let source = r#"int x; // NOLINT: bugprone-exception-escape
/* NOLINTNEXTLINE: modernize-use-nullptr, misc-include-cleaner */
int *π = 0;
// NOLINT: rationale-only
// NOLINT: misc-include-cleaner for a generated header
// NOLINT: misc-include-cleaner, *
// NOLINTBEGIN: misc-include-cleaner
// NOLINTEND: misc-include-cleaner
auto text = "// NOLINT: misc-include-cleaner";
"#
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let args = ["--select", "CPP101", "--fix"];
    check_json(dir.path(), &args, 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let aligned = source
        .replace(
            "NOLINT: bugprone-exception-escape",
            "NOLINT(bugprone-exception-escape)",
        )
        .replace(
            "NOLINTNEXTLINE: modernize-use-nullptr, misc-include-cleaner",
            "NOLINTNEXTLINE(modernize-use-nullptr, misc-include-cleaner)",
        );
    let report = check_json(
        dir.path(),
        &[args.as_slice(), &["--allow-migration", "CPP101"]].concat(),
        1,
    );
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 4);
    assert_eq!(fs::read_to_string(&path).unwrap(), aligned);

    let truncated = "// NOLINT: modernize-use-nullptr\0 and a reason\n";
    fs::write(&path, truncated).unwrap();
    check_json(
        dir.path(),
        &[args.as_slice(), &["--allow-migration", "CPP101"]].concat(),
        0,
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), truncated);
}

#[test]
fn the_last_suppression_can_be_inside_a_larger_comment() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("example.cpp");
    let source = r#"/* Example:
/// NOLINT (misc-include-cleaner)
more text
*/
"#;
    fs::write(&path, source).unwrap();
    check(dir.path(), &["--select", "CPP", "--fix"], 0);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);

    let source = r#"// <qiskit.h> is mentioned before the actual headers.
// NOLINT (misc-include-cleaner)
#include <qiskit/funcs.h>
#include <qiskit.h>
"#;
    fs::write(&path, source).unwrap();
    check(
        dir.path(),
        &["--select", "ALL", "--fix", "--allow-migration", "QISKIT105"],
        0,
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("NOLINT (", "NOLINT(").replace(
            "#include <qiskit/funcs.h>\n#include <qiskit.h>",
            "#include <qiskit.h>\n#include <qiskit/funcs.h>"
        )
    );
}
