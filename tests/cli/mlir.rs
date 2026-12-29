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

const TEST: &str = r#"TEST_F(Parse, Module) {
  auto ir = mlir::parseSourceString<mlir::ModuleOp>(R"mlir(
    module {}
  )mlir", compilerContext.get()\
  );
  ASSERT_TRUE(ir);
  ASSERT_TRUE(succeeded(verify(*ir)));
  ASSERT_TRUE(succeeded(qco::verifyLinearity(*ir)));
}"#;

#[test]
fn removes_only_the_immediate_verification_after_review() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.cpp");
    let source = TEST
        .replace("ir =", "π =")
        .replace("(ir)", "(π)")
        .replace("*ir", "*π")
        .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let report = check_json(dir.path(), &["--select", "MLIR", "--fix"], 1);
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["related"]["line"], 2);
    assert_eq!(found[0]["primary"]["line"], 7);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let expected = source.replace("  ASSERT_TRUE(succeeded(verify(*π)));\r\n", "");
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
fn recognizes_default_file_and_string_parsers_and_success_predicates() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.cpp");
    let mut source = String::new();
    let mut fixed = String::new();
    for (parse, assertion) in [
        (
            "mlir::parseSourceFile<ModuleOp>(file, &ctx)",
            "ASSERT_FALSE(failed(verify(ir.get())));",
        ),
        (
            "mlir::parseSourceFile(file, sources, mlir::ParserConfig(&ctx, true))",
            "EXPECT_FALSE(mlir::verify(*ir).failed());",
        ),
        (
            "mlir::parseSourceString(text, &ctx, name)",
            "EXPECT_TRUE(llvm::succeeded(mlir::verify(*ir)));",
        ),
        (
            "mlir::parseSourceString<mlir::ModuleOp>(text, ParserConfig(ctx.get()))",
            "ASSERT_TRUE(verify(ir.get()).succeeded());",
        ),
    ] {
        let start = format!("void parseTest() {{\n  auto ir = {parse};\n  ASSERT_TRUE(ir);\n");
        fixed.push_str(&format!("{start}}}\n"));
        source.push_str(&format!("{start}  {assertion}\n}}\n"));
    }
    fs::write(&path, source).unwrap();
    check(
        dir.path(),
        &[
            "--select",
            "MLIR101",
            "--fix",
            "--allow-migration",
            "MLIR101",
        ],
        0,
    );
    assert_eq!(fs::read_to_string(path).unwrap(), fixed);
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
        ("compilerContext.get()", "ParserConfig(&ctx, verify)"),
        ("mlir::parseSourceString", "other::parseSourceFile"),
        ("mlir::parseSourceString", "mlir::parseProgram"),
        ("succeeded(verify(*ir))", "failed(verify(*ir))"),
        ("succeeded(verify(*ir))", "verify(*ir).failed()"),
        (
            "ASSERT_TRUE(succeeded(verify(*ir)))",
            "ASSERT_FALSE(succeeded(verify(*ir)))",
        ),
        ("verify(*ir)", "verify(other.get())"),
        ("mlir::parseSourceString", "project::parseSourceString"),
        ("ASSERT_TRUE(ir);", "EXPECT_TRUE(ir);"),
        ("ASSERT_TRUE(ir);", "ASSERT_TRUE(ir && ready);"),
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

#[test]
fn migrates_only_initialized_local_handle_copies() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.cpp");
    let source = r#"namespace { using namespace mlir; }
const Value global = source;
void f(const ::mlir::Value &input, mlir::Operation const *op) {
    const Value local = input;
    mlir::TypedValue<IntegerType> const value = get();
    const Value& ref = input;
    static const Value stored = input;
    const Value a = input, b = input;
    for (const Value x : range) {}
    mlir::Value * const pointer = nullptr;
    const auto copy = input;
    const std::vector<mlir::Value> items;
    // const Value other = input;
    auto text = R"cpp(mlir::Value const ignored;)cpp";
}
"#
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    check(dir.path(), &["--select", "MLIR102", "--fix"], 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let expected = source
        .replace("const Value local", "Value local")
        .replace("IntegerType> const value", "IntegerType> value");
    for _ in 0..2 {
        let parsed = check_json(
            dir.path(),
            &[
                "--select",
                "MLIR102",
                "--fix",
                "--allow-migration",
                "MLIR102",
            ],
            1,
        );
        assert_eq!(parsed["diagnostics"].as_array().unwrap().len(), 7);
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
}

#[test]
fn respects_lexical_scope_and_distinguishes_declarations_from_uses() {
    let dir = tempfile::tempdir().unwrap();
    let source = r#"namespace other { using namespace mlir; }
namespace local { struct Value {}; void f(const Value value); }
namespace shadow {
    using namespace mlir;
    using Value = int;
    void f(const Value value);
    template<class ModuleOp> void g(ModuleOp mod);
}
namespace mlir::qco {
    void f(const ValueRange values);
    void g(ModuleOp module) {
        ModuleOp other = module;
    }
}
using mlir::ModuleOp;
void process(ModuleOp &mod);
ModuleOp mod();
void f(const other::Value value, const mlir::Type type, other::ModuleOp mod);
namespace aliases {
    using Value = int;
    using namespace mlir;
    void f() { const Value v = 1; static_assert(v == 1); }
}
using namespace mlir;
struct Scope {
    void run() { using namespace mlir; const Value v = 2; static_assert(v == 2); }
    using Value = int;
    typedef int ModuleOp;
    void copy(ModuleOp module) { consume(module); }
    void other();
};
void Scope::other() { using namespace mlir; const Value v = 3; static_assert(v == 3); }
struct Other { void run(); };
void Other::run() { const Value handle{}; }
namespace outer {
    using Value = int;
    void local() { using namespace mlir; const Value v = 4; static_assert(v == 4); }
    void direct() { using mlir::Value; const Value handle{}; }
}
"#;
    fs::write(dir.path().join("test.cpp"), source).unwrap();
    let parsed = check_json(dir.path(), &["--select", "MLIR"], 1);
    let found: Vec<_> = parsed["diagnostics"]
        .as_array()
        .unwrap()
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
            ("MLIR102", 10),
            ("MLIR103", 11),
            ("MLIR103", 16),
            ("MLIR102", 34),
            ("MLIR102", 38)
        ]
    );
}

#[test]
fn only_declared_mirrors_require_a_matching_policy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let a = "mlir/.clang-tidy";
    let b = "bindings/mlir/.clang-tidy";
    let header = "# Mirror: mlir/.clang-tidy and bindings/mlir/.clang-tidy must stay identical.\n";
    for path in [a, b] {
        fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        fs::write(root.join(path), format!("# {path}\n")).unwrap();
    }
    check(root, &["--select", "MLIR104"], 0);
    fs::write(root.join(a), header).unwrap();
    for input in [a, "bindings", "."] {
        let report = check_json(root, &["--select", "MLIR104", input], 1);
        let [finding] = &report["diagnostics"].as_array().unwrap()[..] else {
            panic!("{report}")
        };
        assert_eq!(finding["primary"]["path"], b);
        assert_eq!(finding["related"]["path"], a);
    }
    fs::remove_file(root.join(a)).unwrap();
    check(root, &["--select", "MLIR104", b], 0);
    fs::write(root.join(b), header).unwrap();
    check(root, &["--select", "MLIR104", b], 1);
    fs::write(
        root.join("mqt-checks.toml"),
        format!("[per-file-ignores]\n'{a}'=['MLIR104']"),
    )
    .unwrap();
    check(root, &["--select", "MLIR104", b], 0);
}

#[test]
fn rename_only_complete_module_parameters_with_direct_uses() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.cpp");
    let run = || {
        check(
            dir.path(),
            &[
                "--select",
                "MLIR",
                "--fix",
                "--allow-migration",
                "MLIR102",
                "--allow-migration",
                "MLIR103",
            ],
            1,
        )
    };
    let prefix = concat!(
        "auto f = [](mlir::ModuleOp module) { module.walk(visit); use(module); };\r\n",
        "void run(mlir::ModuleOp mod, int module) { mod.walk(visit); use(mod, module); }\r\n",
    );
    let rest = r#"void other(int module) { use(module); }
void conflict(mlir::ModuleOp mod) { use(moduleOp, mod); }
void shadowMod(mlir::ModuleOp mod) { { int mod = 0; print(mod); } }
void shadow(mlir::ModuleOp module) { { int module = 0; print(module); } }
void nested(mlir::ModuleOp module) { run([&] { use(module); }); }
void macro(mlir::ModuleOp module) { LOG(module); }
void qualified(mlir::ModuleOp module) { use(other.module, module); }
void adjacent(mlir::ModuleOp module) { const mlir::Value y = get(); use(module); }
"#;
    fs::write(&path, format!("{prefix}{rest}")).unwrap();
    run();
    run();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        concat!(
            "auto f = [](mlir::ModuleOp moduleOp) { moduleOp.walk(visit); use(moduleOp); };\r\n",
            "void run(mlir::ModuleOp moduleOp, int module) { moduleOp.walk(visit); use(moduleOp, module); }\r\n",
        ).to_owned() + &rest.replace("const mlir::Value", "mlir::Value"),
    );
    for (name, annotation) in [
        ("mod", "/// @p mod"),
        ("module", "/// \\param[in] module input"),
        ("mod", "#define HANDLE mod"),
    ] {
        let text = format!("{annotation}\nvoid f(mlir::ModuleOp {name}) {{ use({name}); }}");
        fs::write(&path, &text).unwrap();
        run();
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
}

#[test]
fn update_direct_llvm_casts_only_with_visible_replacements() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lower.cpp");
    let controls = r#"#define TRY(x) llvm::dyn_cast_or_null<T>(x)
namespace local {
using mlir::dyn_cast_or_null;
auto test(Op op) { return dyn_cast_or_null<A>(op); }
}
namespace shadow {
using namespace mlir;
template<class T> bool isa_and_nonnull(T op);
auto test(Op op) { return isa_and_nonnull<A>(op); }
}
void untouched(Op op) {
    dyn_cast_or_null<T>(op);
    other::llvm::cast_or_null<A>(op);
    op.isa_and_nonnull<T>(x);
    llvm::unique_dyn_cast_or_null<T>(x);
    auto address = &mlir::cast_or_null<T>;
    // llvm::cast_or_null<A>(op)
    log("mlir::isa_and_nonnull<A>(op)");
}
"#;
    let code = r#"namespace mlir::qco {
void run() {
#define APPLY(x) \
  if (x) { g(y, /*reverse=*/true); }
}
void test(Op op) {
    if (isa_and_nonnull<A, B>(op))
        consume(dyn_cast_or_null<A>(op));
    consume(::llvm::cast_or_null<A>(op));
    consume(mlir::dyn_cast_or_null<T>(op));
}
}
"#;
    let source = format!("{controls}{code}");
    fs::write(&path, &source).unwrap();
    let args = [
        "--select",
        "MLIR105",
        "--fix",
        "--allow-migration",
        "MLIR105",
    ];
    let result = check_json(dir.path(), &args[..3], 1);
    assert_eq!(result["diagnostics"].as_array().unwrap().len(), 4);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    check(dir.path(), &args, 0);
    let revised = code
        .replace("isa_and_nonnull", "isa_and_present")
        .replace("cast_or_null", "cast_if_present");
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        format!("{controls}{revised}")
    );
}

#[test]
fn nested_cast_fixes_compose_with_renames_and_assertions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test_ops.cpp");
    let source = "void visit(mlir::ModuleOp mod) { check(mlir::dyn_cast_or_null<T>(mod)); }\nvoid test(Op op) { EXPECT_TRUE(llvm::cast_or_null<A>(op) == other); }\n";
    let both = "MLIR103,CPP109,MLIR105";
    for order in [
        &[both][..],
        &["MLIR105", "MLIR103,CPP109"][..],
        &["MLIR103,CPP109", "MLIR105"][..],
    ] {
        fs::write(&path, source).unwrap();
        for (i, code) in order.iter().enumerate() {
            check(
                dir.path(),
                &["--select", both, "--fix", "--allow-migration", code],
                i32::from(i + 1 < order.len()),
            );
        }
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "void visit(mlir::ModuleOp moduleOp) { check(mlir::dyn_cast_if_present<T>(moduleOp)); }\nvoid test(Op op) { EXPECT_EQ(llvm::cast_if_present<A>(op), other); }\n"
        );
    }
}
