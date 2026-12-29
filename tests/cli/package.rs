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

use super::{check, check_json, parse_json};
use std::fs;

#[test]
fn coverage_options_follow_their_section() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let args = ["--select", "PKG109", "--fix", "--allow-migration", "PKG109"];
    let top = "[tool.coverage]\n";
    let options = "precision = 1\nshow_missing = true\n";
    let run = "[tool.coverage.run]\nsource = ['mqt']\n\n";
    let report = "[tool.coverage.report]\n";
    for (before, after) in [
        (
            format!(
                "{top}branch = true\nsource = [\"lib\"]\nfail_under = 83.5\nparallel = false\n"
            ),
            format!(
                "{top}run.branch = true\nrun.source = [\"lib\"]\nreport.fail_under = 83.5\nrun.parallel = false\n"
            ),
        ),
        (
            format!("{top}run.parallel = true\n{options}report.sort = 'Name'\n"),
            format!(
                "{top}run.parallel = true\nreport.precision = 1\nreport.show_missing = true\nreport.sort = 'Name'\n"
            ),
        ),
        (
            format!("{top}{options}\n{run}{report}skip_empty = true\n"),
            format!("{run}{report}{options}skip_empty = true\n"),
        ),
        (
            format!("{top}{options}\n{report}{options}"),
            format!("{report}{options}"),
        ),
    ] {
        let before = before.replace('\n', "\r\n");
        fs::write(&path, &before).unwrap();
        check(dir.path(), &args[..3], 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        check(dir.path(), &args, 0);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            after.replace('\n', "\r\n")
        );
        assert_eq!(
            check_json(dir.path(), &args, 0)["changed"],
            serde_json::json!([])
        );
    }
    for body in [
        "misspelled = true",
        "include = ['*.py']",
        "fail_under = 101",
        "parallel = 0",
        "precision = 1\nreport.precision = 2",
        "precision = 1\nshow_missing = true\n[tool.coverage.report]\nprecision = 1",
        "skip_empty = 'false'",
        "precision = 10",
        "skip_covered = true\n[tool.coverage.report] # notes",
        "precision = 1\n[other]\n[tool.coverage.report]",
    ] {
        let source = format!("{top}{body}\n");
        fs::write(&path, &source).unwrap();
        let report = check_json(dir.path(), &args, 1);
        assert!(report["diagnostics"][0]["replacement"].is_null());
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
    fs::write(
        path,
        "[tool.other]\nprecision = 1\n[tool.coverage.report]\nshow_missing = true\n",
    )
    .unwrap();
    check(dir.path(), &args, 0);
}

#[test]
fn keep_coverage_of_real_code_that_mentions_stub_syntax() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let args = ["--select", "PKG113", "--fix", "--allow-migration", "PKG113"];
    let source = r#"[tool.coverage.report]
exclude_also = [
  '\.\.\.',
  "if TYPE_CHECKING:",
  '^\s*if TYPE_CHECKING:',
  'raise AssertionError',
]
"#
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let report = check_json(dir.path(), &args[..3], 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 2);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    check(dir.path(), &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("  '\\.\\.\\.',\r\n  \"if TYPE_CHECKING:\",\r\n", "")
    );
    for report in [
        "exclude_also = ['...']",
        "exclude_also = [\n  'if TYPE_CHECKING:', # legacy\n]",
        "exclude_lines = [\n  '\\.\\.\\.',\n]",
        "exclude_lines = []\nexclude_also = [\n  '\\.\\.\\.',\n]",
    ] {
        let custom = format!("[tool.coverage.report]\n{report}\n");
        fs::write(&path, &custom).unwrap();
        let data = check_json(dir.path(), &args, 1);
        assert!(data["diagnostics"][0]["replacement"].is_null());
        assert_eq!(fs::read_to_string(&path).unwrap(), custom);
    }
}

#[test]
fn coverage_edits_leave_interleaved_settings_to_their_own_rules() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let codes = "PKG109,LINT101";
    let mixed = "tool.coverage.branch = true
tool.ruff.lint.select = ['F']
tool.coverage.fail_under = 80
tool.coverage.omit = ['tests']
";
    fs::write(&path, mixed).unwrap();
    let data = check_json(
        dir.path(),
        &["--select", codes, "--fix", "--allow-migration", codes],
        1,
    );
    let remaining = data["diagnostics"].as_array().unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0]["primary"]["line"], 4);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        mixed
            .replace(".branch", ".run.branch")
            .replace(".fail_under", ".report.fail_under")
            .replace("['F']", "[ \"ALL\" ]")
    );
}

#[test]
fn editable_native_builds_track_shared_inputs_and_keep_custom_keys() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let args = ["--select", "PKG114", "--fix", "--allow-migration", "PKG114"];
    let config = r#"[build-system]
build-backend = "scikit_build_core.build"

[tool.uv]
cache-keys = [
  { file = "pyproject.toml" },
  { git = { commit = true } },
  { file = "bindings/**/*.cpp" },
  { file = "include/**" },
  { env = "SKBUILD_CMAKE_ARGS" },
]
"#
    .replace('\n', "\r\n");
    fs::write(&path, &config).unwrap();
    check(dir.path(), &args[..3], 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), config);
    check(dir.path(), &args, 0);
    let expected = config.replace(
        "\r\n]\r\n",
        "\r\n  { file = \"CMakeLists.txt\" },\r\n  { file = \"cmake/**/*\" },\r\n  { file = \"src/**/*\" },\r\n]\r\n",
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    check(dir.path(), &args, 0);
    for source in [
        config.replace("scikit_build_core.build", "uv_build"),
        format!("{config}\n[tool.scikit-build.cmake]\nsource-dir = 'lib'\n"),
    ] {
        fs::write(&path, &source).unwrap();
        check(dir.path(), &args, 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
    let missing = config.split_once("[tool.uv]").unwrap().0;
    fs::write(&path, missing).unwrap();
    let report = check_json(dir.path(), &args, 1);
    assert!(report["diagnostics"][0]["replacement"].is_null());
}

#[test]
fn package_groups_resolve_across_includes_defaults_and_wheel_overrides() {
    let dir = super::project_with_hooks();
    let root = dir.path();
    let path = root.join("pyproject.toml");
    let source = r#"# π
[dependency-groups]
"Test-Base" = ["TEST.BASE"]
dev = [{ include-group = 'test__base' }]
[tool.uv]
required-version = '>=1.0.0'
default-groups = ["DEV"]
[tool.cibuildwheel]
test-groups = ["dev", "TEST.BASE"] # TEST.BASE
[tool.cibuildwheel.windows]
test-groups = "test-base  missing"
[[tool.cibuildwheel.overrides]]
select = "*-manylinux_*"
test-groups = ["TEST_base"]
[[tool.cibuildwheel.overrides]]
select = "*-win_arm64"
test-groups = []
"#
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let report = check_json(root, &["--select", "PKG"], 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 6);
    assert_eq!(report["diagnostics"][0]["related"]["line"], 3);
    let expected = source
        .replace("test__base", "Test-Base")
        .replace("\"DEV\"", "\"dev\"")
        .replace("\"dev\", \"TEST.BASE\"", "\"dev\", \"Test-Base\"")
        .replace("test-base  ", "Test-Base  ")
        .replace("TEST_base", "Test-Base");
    let after = check(
        root,
        &["--select", "ALL", "--fix", "--json", "pyproject.toml"],
        1,
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    let report = parse_json(&after);
    let missing = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"] == "PKG101")
        .unwrap();
    assert_eq!(
        missing["primary"]["bytes"]["start"],
        expected.find("missing").unwrap()
    );
    assert_eq!(missing["related"]["line"], 2);
    assert!(missing["replacement"].is_null());
    assert!(check(root, &["--select", "PKG102", "--diff"], 0).is_empty());
}

#[test]
fn wheel_install_groups_must_belong_to_this_checkout() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source=r#"[dependency-groups]
test-base = []
[tool.cibuildwheel]
before-build = 'uv pip install --project "{package}" --group="TEST_BASE" --group missing' # TEST_BASE
before-test = "uv pip install --group other --project nested"
[tool.cibuildwheel.windows]
before-build = "uv pip install --group=other && echo done"
before-test = ["cd other", "uv pip install --group other"]
[[tool.cibuildwheel.overrides]]
select="*-linux*"
before-build = "uv pip install --group $GROUP"
before-test = "uv pip install --only-binary cryptography --group TEST.BASE"
"#.replace('\n',"\r\n");
    fs::write(&path, &source).unwrap();
    let args = ["--select", "PKG101,PKG102", "--fix"];
    let parsed = check_json(dir.path(), &args, 1);
    let issues = parsed["diagnostics"].as_array().unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0]["code"], "PKG101");
    assert!(issues[0]["message"].as_str().unwrap().contains("`missing`"));
    let expected = source
        .replace("\"TEST_BASE\"", "\"test-base\"")
        .replace("TEST.BASE", "test-base");
    assert_eq!(fs::read_to_string(path).unwrap(), expected);
    assert!(check(dir.path(), &["--select", "PKG102", "--diff"], 0).is_empty());
}

#[test]
fn license_classifiers_require_an_explicit_license_before_removal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = "[project]
license = 'MIT'
classifiers = [
    'License :: OSI Approved :: MIT License',
    'License :: OSI Approved', # explain
    'Topic :: Software Development',
]
";
    let args = ["--select", "PKG112", "--fix", "--allow-migration", "PKG112"];
    fs::write(&path, source).unwrap();
    let result = check_json(dir.path(), &args[..3], 1);
    assert_eq!(result["diagnostics"].as_array().unwrap().len(), 2);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let result = check_json(dir.path(), &args, 1);
    let remaining = result["diagnostics"].as_array().unwrap();
    assert_eq!(remaining.len(), 1);
    assert!(remaining[0]["replacement"].is_null());
    let corrected = source.replace("    'License :: OSI Approved :: MIT License',\n", "");
    assert_eq!(fs::read_to_string(&path).unwrap(), corrected);

    for license in ["", "license = {file = 'LICENSE'}", "license = '  '"] {
        let manual = source.replace("license = 'MIT'", license);
        fs::write(&path, &manual).unwrap();
        let result = check_json(dir.path(), &args, 1);
        assert_eq!(result["diagnostics"].as_array().unwrap().len(), 2);
        assert_eq!(fs::read_to_string(&path).unwrap(), manual);
    }
    fs::write(&path, source.replace("License ::", "Private :: License ::")).unwrap();
    check_json(dir.path(), &args, 0);
}

#[test]
fn python_classifiers_keep_supported_minors_and_review_ambiguous_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = "[project]
requires-python = '>=3.11.5'
classifiers = [
    'Programming Language :: Python :: 3.8', # explain
    'Programming Language :: Python :: 3.9',
    'Programming Language :: Python :: 3.10',
    'Programming Language :: Python :: 3.11',
]
"
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let args = ["--select", "PKG107", "--fix", "--allow-migration", "PKG107"];
    let parsed = check_json(dir.path(), &args, 1);
    let issues = parsed["diagnostics"].as_array().unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0]["related"]["line"], 2);
    assert!(issues[0]["replacement"].is_null());
    let expected=source.replace("    'Programming Language :: Python :: 3.9',\r\n    'Programming Language :: Python :: 3.10',\r\n","");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    let unsupported = source.replace("3.11.5", "3.12");
    fs::write(&path, &unsupported).unwrap();
    check_json(dir.path(), &args, 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), unsupported);
    fs::write(&path, source.replace("3.11.5", "3.11.5,<4")).unwrap();
    check_json(dir.path(), &args, 0);
}

#[test]
fn wheel_and_self_extras_resolve_only_against_static_project_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = r#"[project]
name = "mqt.example"
[project.optional-dependencies]
use-qpu = ["other[ignored]"]
all = ["MQT_example[Use.QPU, absent] ; python_version >= '3.11'", "mqt-example[elsewhere] @ file:///other"]
[tool.cibuildwheel]
test-extras = ["use_qpu"]
[tool.cibuildwheel.linux]
test-extras = "use-qpu,missing"
[[tool.cibuildwheel.overrides]]
select = "cp313-*"
test-extras = ["old"]
"#;
    fs::write(&path, source).unwrap();
    let parsed = check_json(dir.path(), &["--select", "PKG106", "--fix"], 1);
    let names: Vec<_> = parsed["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            let span = &d["primary"]["bytes"];
            &source
                [span["start"].as_u64().unwrap() as usize..span["end"].as_u64().unwrap() as usize]
        })
        .collect();
    assert_eq!(names, ["absent", "missing", "old"]);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    check(dir.path(), &["--select", "PKG102", "--fix"], 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source
            .replace("Use.QPU", "use-qpu")
            .replace("use_qpu", "use-qpu")
    );
    fs::write(&path, "[project]\nname='mqt-example'\ndynamic=['optional-dependencies']\n[tool.cibuildwheel]\ntest-extras=['generated']").unwrap();
    check(dir.path(), &["--select", "PKG106"], 0);
}

#[test]
fn group_cycles_resolve_aliases_but_allow_repeated_includes_and_diamonds() {
    let dir = tempfile::tempdir().unwrap();
    let source = r#"[dependency-groups]
a-base = [{include-group = "b"}, {include-group = "c"}]
b = [{include-group = "d"}, {include-group = "d"}]
c = [{include-group = "d"}]
d = [{include-group = "A__Base"}]
e = [{include-group = "e"}]
"bad name" = []
"#;
    fs::write(dir.path().join("pyproject.toml"), source).unwrap();
    let report = check_json(dir.path(), &["--select", "PKG103,PKG105"], 1);
    let diagnostics = report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 3);
    assert_eq!(diagnostics[0]["primary"]["line"], 5);
    assert_eq!(diagnostics[0]["related"]["line"], 2);
    assert_eq!(diagnostics[1]["primary"]["line"], 6);
    assert_eq!(diagnostics[1]["related"]["line"], 6);
    assert_eq!(diagnostics[2]["code"], "PKG103");
    assert_eq!(diagnostics[2]["primary"]["line"], 7);
}

#[test]
fn package_groups_require_a_unique_plain_reference() {
    let dir = super::project_with_hooks();
    let path = dir.path().join("pyproject.toml");
    let source = r#"
[dependency-groups]
base-group = []
base_group = []
test = []
[tool.uv]
required-version = '>=1.0.0'
default-groups = "all"
[tool.cibuildwheel]
test-groups = ["BASE.GROUP", "T\u0045ST", """TEST"""]
overrides = [{select = "*", test-groups = ["unlisted"]}]
[tool.other]
test-groups = ["unrelated"]
"#;
    fs::write(&path, source).unwrap();
    let result = check(dir.path(), &["--select", "PKG", "--fix", "--json"], 1);
    let report = parse_json(&result);
    let diagnostics = report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics[0]["code"], "PKG104");
    assert_eq!(diagnostics[0]["primary"]["line"], 4);
    assert_eq!(diagnostics[0]["related"]["line"], 3);
    assert_eq!(diagnostics[1]["code"], "PKG101");
    assert!(result.contains("unlisted"));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    fs::write(
        dir.path().join("mqt-checks.toml"),
        "[per-file-ignores]\n'pyproject.toml' = ['PKG']",
    )
    .unwrap();
    let report = check_json(dir.path(), &["--select", "ALL"], 1);
    let diagnostics = report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 3);
    assert!(
        diagnostics
            .iter()
            .all(|d| d["code"].as_str().unwrap().starts_with("LINT"))
    );
}

const UV: &str = env!("MQT_UV_MINIMUM");

#[test]
fn shared_uv_floor_preserves_newer_constraints_and_standalone_precedence() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("pyproject.toml");
    let args = [
        "--select",
        "PKG110",
        "--fix",
        "--allow-migration",
        "PKG110",
        "pyproject.toml",
    ];
    let setting = format!("required-version = \">={UV}\"");
    let absent = "[project]\r\nname='demo'\r\n";
    fs::write(&path, absent).unwrap();
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        format!("{absent}\r\n[tool.uv]\r\n{setting}\r\n")
    );
    let project = "[tool.uv] # policy\r\npackage = false";
    fs::write(&path, project).unwrap();
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        project.replace("\r\n", &format!("\r\n{setting}\r\n"))
    );
    let uv = root.join("uv.toml");
    for (spec, status) in [
        (">=1.2", 0),
        ("==1.0", 0),
        ("==1.3.*", 0),
        (">=1.3,<1.4", 0),
        (">=0.1,<0.12", 1),
        ("==0.9", 1),
        ("<0.14", 1),
    ] {
        let text = format!("required-version='{spec}'");
        fs::write(&uv, &text).unwrap();
        check(root, &args, status);
        assert_eq!(fs::read_to_string(&uv).unwrap(), text);
    }
    fs::write(&uv, "[pip]\nindex-url = 'https://example.com'\n").unwrap();
    check(root, &args, 0);
    assert!(
        fs::read_to_string(&uv)
            .unwrap()
            .starts_with(&format!("{setting}\n[pip]"))
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        project.replace("\r\n", &format!("\r\n{setting}\r\n"))
    );
}

#[test]
fn update_uv_and_devcontainer_in_one_pass() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("pyproject.toml");
    fs::create_dir(root.join(".devcontainer")).unwrap();
    let docker = root.join(".devcontainer/Dockerfile");
    let old = "[tool.uv]\nrequired-version = '>= 0.13.4' # π\n";
    let copy = "FROM alpine\nCOPY --from=ghcr.io/astral-sh/uv:0.13.4 /uv /usr/bin/\n";
    fs::write(&docker, copy).unwrap();
    let pair = "PKG108,PKG110";
    fs::write(&path, old.replace("0.13.4", "0.13")).unwrap();
    check(
        root,
        &["--select", pair, "--fix", "--allow-migration", "PKG110"],
        1,
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        old.replace("0.13.4", UV)
    );
    assert_eq!(fs::read_to_string(&docker).unwrap(), copy);
    fs::write(&path, old).unwrap();
    let report = check_json(root, &["--select", pair, "--fix", "pyproject.toml"], 1);
    assert_eq!(report["changed"], serde_json::json!([]));
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 2);
    let args = [
        "--select",
        pair,
        "--fix",
        "--allow-migration",
        pair,
        "pyproject.toml",
    ];
    check(root, &args, 0);
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        old.replace("0.13.4", UV)
    );
    assert_eq!(
        fs::read_to_string(docker).unwrap(),
        copy.replace("0.13.4", UV)
    );
}

#[test]
fn devcontainer_uses_the_effective_uv_floor_and_one_literal_image() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = ".devcontainer/Dockerfile";
    fs::create_dir(root.join(".devcontainer")).unwrap();
    fs::write(
        root.join("pyproject.toml"),
        "[tool.uv]\nrequired-version = '>=1.2.0'",
    )
    .unwrap();
    let docker = root.join(path);
    let copy = "COPY --from=ghcr.io/astral-sh/uv:1.2.0 /uv /uvx /usr/local/bin/";
    let recipe = format!("FROM base\r\n# π\r\n{copy}\r\n");
    fs::write(&docker, &recipe).unwrap();
    check(root, &["--select", "PKG", path], 0);
    fs::write(root.join("uv.toml"), "required-version = '>=1.3.1'").unwrap();
    let report = check_json(root, &["--select", "PKG", "--fix", "uv.toml"], 1);
    assert_eq!(report["diagnostics"][0]["related"]["path"], "uv.toml");
    assert_eq!(fs::read_to_string(&docker).unwrap(), recipe);
    let args = [
        "--select",
        "PKG",
        "--fix",
        "--allow-migration",
        "PKG108",
        path,
    ];
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&docker).unwrap(),
        recipe.replace("1.2.0", "1.3.1")
    );
    for input in [
        recipe.replace("1.2.0", "1.3.2"),
        recipe.replace("1.2.0", "1.2.0@sha256:abc"),
        recipe.replace("1.2.0", "${UV_VERSION}"),
        format!("FROM build\n{recipe}"),
        format!("FROM base\nRUN <<EOF\n{copy}\nEOF\n"),
        format!("FROM base\nRUN echo \\\n# example\n{copy}\n"),
    ] {
        fs::write(&docker, &input).unwrap();
        check(root, &args, 0);
        assert_eq!(fs::read_to_string(&docker).unwrap(), input);
    }
}

#[test]
fn modern_tool_bounds_are_scoped_to_dependency_groups() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = r#"[build-system]
requires = ["sphinx"]
[project]
name="demo"
dependencies=["pytest","qiskit"]
[project.optional-dependencies]
docs=["sphinx"]
[dependency-groups]
checks = ['Pytest_Xdist[psutil]>=3.8', 'qiskit', 'numpy', 'mqt-core', 'ipywidgets', "sphinx", # π
 "pytest>=9", "pytest-cov>=7.1", "furo>=2025.12.19", "pytest-mock~=3.1.0"]
dev=[{include-group="checks"}, "pytest>=10", "pytest>=9.2,<10", "pytest==9.2.*"]
"#
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let before = check_json(dir.path(), &["--select", "PKG111", "--fix"], 1);
    assert_eq!(before["diagnostics"].as_array().unwrap().len(), 4);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let args = ["--select", "PKG111", "--fix", "--allow-migration", "PKG111"];
    check(dir.path(), &args, 0);
    check(dir.path(), &args, 0);
    let expected = source
        .replace("~=3.1.0", "~=3.17.0")
        .replace("[psutil]>=3.8", "[psutil]>=3.9")
        .replace("\"sphinx\", #", "\"sphinx>=9.0.4\", #")
        .replace("\"pytest>=9\",", "\"pytest>=9.2\",");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    let manual = r#"[dependency-groups]
test = ['pytest; os_name=="posix"', "pytest==9.0", "pytest>=9,<9.1", "pytest\u003e=8"]
"#;
    fs::write(&path, manual).unwrap();
    let report = check_json(dir.path(), &args, 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 4);
    assert_eq!(fs::read_to_string(path).unwrap(), manual);
}

#[test]
fn raising_tool_bounds_composes_with_coverage_insertion() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("pyproject.toml");
    let before = "[dependency-groups]\ntest=[\"pytest\", \"pytest-xdist\"]";
    let after =
        "[dependency-groups]\ntest=[\"pytest>=9.2\", \"pytest-cov>=7.1\", \"pytest-xdist>=3.9\"]";
    fs::write(root.join("noxfile.py"), "mqt.nox.tests(session)\n").unwrap();
    let both = "PKG111,NOX108";
    for order in [&[both][..], &["PKG111", "NOX108"], &["NOX108", "PKG111"]] {
        fs::write(&path, before).unwrap();
        for (i, key) in order.iter().enumerate() {
            check(
                root,
                &["--select", both, "--fix", "--allow-migration", key],
                i32::from(i + 1 < order.len()),
            );
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), after);
    }
}

#[test]
fn package_urls_follow_the_readme_and_changelog() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("pyproject.toml");
    let readme = root.join("README.md");
    let src = concat!(
        "[project]\r\nname='MQT.Demo'\r\n[project.urls] # published\r\n",
        "'Source Code'='https://github.com/acme/demo.git'\r\n",
    );
    let doc = "https://mqt.readthedocs.io/projects/demo";
    let changelog = "https://github.com/acme/demo/blob/main/CHANGELOG.md";
    fs::write(&path, src).unwrap();
    fs::write(
        &readme,
        format!("[Docs]({doc})\n[Suite](https://mqt.readthedocs.io)\n"),
    )
    .unwrap();
    fs::write(root.join("CHANGELOG.md"), "# Changes\n").unwrap();
    let args = [
        "--select",
        "PKG115,PKG116",
        "--fix",
        "--allow-migration",
        "PKG115,PKG116",
    ];
    for (input, code) in [("README.md", "PKG115"), ("CHANGELOG.md", "PKG116")] {
        let d = check_json(root, &["--select", args[1], "--fix", input], 1);
        assert_eq!(d["diagnostics"].as_array().unwrap().len(), 1);
        assert_eq!(d["diagnostics"][0]["code"], code);
        assert_eq!(d["diagnostics"][0]["primary"]["path"], "pyproject.toml");
        assert_eq!(fs::read_to_string(&path).unwrap(), src);
    }
    check(root, &args, 0);
    let result = fs::read_to_string(&path).unwrap();
    assert!(result.contains(&format!("Documentation = \"{doc}\"\r\n")));
    assert!(result.contains(&format!("Changelog = \"{changelog}\"\r\n")));
    fs::write(
        &path,
        format!("{src}\"What's New?\" = 'elsewhere'\r\nD_ocs = 'custom'\r\n"),
    )
    .unwrap();
    check(root, &args[..2], 0);
    fs::write(&path, src).unwrap();
    fs::write(
        &readme,
        format!("`[Docs]({doc})`\n[Other](https://mqt.readthedocs.io/projects/other)\n"),
    )
    .unwrap();
    check(root, &["--select", "PKG115"], 0);
    fs::write(
        &readme,
        format!("<a href='{doc}/latest/'>Guide</a> [Docs]({doc})\n"),
    )
    .unwrap();
    let result = check_json(
        root,
        &["--select", "PKG115", "--fix", "--allow-migration", "PKG115"],
        1,
    );
    assert_eq!(
        result["diagnostics"][0]["replacement"],
        serde_json::Value::Null
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), src);
}

#[test]
fn native_build_directories_separate_tags_and_configurations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("pyproject.toml");
    let source = "[build-system]\nbuild-backend='scikit_build_core.build'\n[tool.scikit-build]\n";
    let args = ["--select", "PKG117", "--fix", "--allow-migration", "PKG117"];
    for template in [
        "build/python/{build_type}",
        "build/python/{wheel_tag}",
        "build/python",
    ] {
        let config = format!("{source}build-dir = '{template}' # cache\n");
        fs::write(&path, &config).unwrap();
        check(root, &args[..3], 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), config);
        check(root, &args, 0);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            config.replace(template, "build/python/{wheel_tag}/{build_type}")
        );
    }
    for key in [
        "",
        "build-dir=''",
        "build-dir='build/{build_type}-{wheel_tag}'",
    ] {
        fs::write(&path, format!("{source}{key}")).unwrap();
        check(root, &args[..2], 0);
    }
    fs::write(
        &path,
        format!("{source}build-dir='build/{{{{wheel_tag}}}}/{{build_type}}'"),
    )
    .unwrap();
    let report = check_json(root, &args, 1);
    assert!(report["changed"].as_array().unwrap().is_empty());
}

#[test]
fn resolve_wheel_build_groups_in_the_package() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = r#"[dependency-groups]
build-base = []
[tool.cibuildwheel]
before-build = "uv pip install --group Build_Base" # compile
before-test = "uv pip install --group build-base"
[tool.cibuildwheel.windows]
before-build = ["cd native", "uv pip install --group build-base"]
[tool.cibuildwheel.macos]
before-build = "uv pip install --project native --group local"
[[tool.cibuildwheel.overrides]]
select="cp*"
before-build = ['uv pip install --only-binary=:all: --group="build-base"']
"#;
    fs::write(&path, source).unwrap();
    let args = [
        "--select",
        "PKG102,PKG118",
        "--fix",
        "--allow-migration",
        "PKG118",
    ];
    let result = check_json(dir.path(), &args[..3], 1);
    let issues = result["diagnostics"].as_array().unwrap();
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0]["related"]["line"], 1);
    let spelled = source.replace("Build_Base", "build-base");
    assert_eq!(fs::read_to_string(&path).unwrap(), spelled);
    let expected = spelled
        .replace(
            r#""uv pip install --group build-base" # compile"#,
            r#"'uv pip install --project "{package}" --group build-base' # compile"#,
        )
        .replace(
            "install --only-binary",
            r#"install --project "{package}" --only-binary"#,
        );
    for original in [&spelled, source] {
        fs::write(&path, original).unwrap();
        check(dir.path(), &args, 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
}

#[test]
fn migrate_wheel_test_groups_together_across_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = r#"[dependency-groups]
test-base = []
sdk = []
[tool.cibuildwheel]
before-test = "uv pip install --group TEST_BASE --group sdk" # regular
[[tool.cibuildwheel.overrides]]
select="cp3??t-*"
before-test = ["uv pip install --group=test-base"]
"#;
    let args = [
        "--select",
        "PKG101,PKG102,PKG119",
        "--fix",
        "--allow-migration",
        "PKG119",
    ];
    fs::write(&path, source).unwrap();
    check(dir.path(), &args, 0);
    let expected = source
        .replace("before-test", "test-groups")
        .replace(
            "\"uv pip install --group TEST_BASE --group sdk\"",
            r#"[ "test-base", "sdk" ]"#,
        )
        .replace(
            r#"["uv pip install --group=test-base"]"#,
            r#"[ "test-base" ]"#,
        );
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    for value in [
        "--only-binary cryptography --group test-base",
        "--group test-base && echo done",
        "--group missing",
    ] {
        let mixed = source
            .replace("TEST_BASE", "test-base")
            .replace("--group=test-base", value);
        fs::write(&path, &mixed).unwrap();
        let data = check_json(dir.path(), &args, 1);
        assert!(
            data["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["replacement"].is_null())
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), mixed);
    }
}

#[test]
fn pytest_minimum_applies_to_the_runner_and_the_resolver() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let args = ["--select", "PKG111", "--fix", "--allow-migration", "PKG111"];
    for config in ["tool.pytest", "tool.pytest.ini_options"] {
        let project = format!(
            "[dependency-groups]\r\ntest = ['pytest>=9.1']\r\n[{config}]\r\nminversion = '9.0.1' # local"
        );
        fs::write(&path, &project).unwrap();
        let initial = check_json(dir.path(), &["--select", "PKG111", "--fix"], 1);
        assert_eq!(initial["diagnostics"].as_array().unwrap().len(), 2);
        assert_eq!(fs::read_to_string(&path).unwrap(), project);
        check(dir.path(), &args, 0);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            project.replace("9.1", "9.2").replace("9.0.1", "9.2")
        );
    }
    fs::write(&path, "[tool.pytest] # direct\nstrict = true").unwrap();
    check(dir.path(), &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "[tool.pytest] # direct\nminversion = \"9.2\"\nstrict = true"
    );
    for valid in [
        "[tool.pytest]\nminversion='10.1'",
        "[tool.demo]\nminversion='1'",
    ] {
        fs::write(&path, valid).unwrap();
        check(dir.path(), &args, 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), valid);
    }
}
