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

const PATH: &str = "cmake/ExternalDependencies.cmake";

#[test]
fn uses_the_fetched_tag_and_preserves_the_pin() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("cmake")).unwrap();
    let source = r#"# π
set(DEP_MINIMUM_VERSION 1.9)
set(DEP_VERSION "1.9.4" CACHE STRING "Advertised version")
if(NOT TARGET dep)
  SET(DEP_REV
      "0123456789abcdef0123456789abcdef01234567" # tag=v1.10.0
      CACHE STRING "Source revision")
  fetchcontent_declare(dep GIT_TAG "${DEP_REV}")
endif()
"#
    .replace('\n', "\r\n");
    let path = root.join(PATH);
    fs::write(&path, &source).unwrap();
    for target in [".", "cmake", PATH] {
        let report = check_json(root, &["--select", "CMAKE", "--strict", target], 1);
        let findings = report["diagnostics"].as_array().unwrap();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "CMAKE102");
        assert_eq!(findings[0]["primary"]["line"], 3);
        assert_eq!(findings[0]["related"]["line"], 6);
    }
    let diff = check(root, &["--select", "CMAKE102", "--diff"], 1);
    assert!(diff.contains("+set(DEP_VERSION \"1.10.0\""));
    check(root, &["--select", "ALL", "--fix"], 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    check(
        root,
        &[
            "--select",
            "CMAKE",
            "--fix",
            "--allow-migration",
            "CMAKE102",
        ],
        0,
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("1.9.4", "1.10.0")
    );
    assert!(check(root, &["--select", "CMAKE", "--diff"], 0).is_empty());

    let broken = source.replace("tag=v1.10.0", "tag=v1.8.9");
    fs::write(&path, &broken).unwrap();
    let data = check_json(
        root,
        &[
            "--select",
            "CMAKE",
            "--fix",
            "--allow-migration",
            "CMAKE102",
        ],
        1,
    );
    let findings = data["diagnostics"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["code"], "CMAKE101");
    assert_eq!(findings[0]["primary"]["line"], 6);
    assert_eq!(findings[0]["related"]["line"], 2);
    assert_eq!(fs::read_to_string(&path).unwrap(), broken);
}

#[test]
fn skips_ambiguous_defaults_and_ignores_lookalikes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("cmake")).unwrap();
    let path = root.join(PATH);
    let prefix = r#"set(DEP_MINIMUM_VERSION 2.0.0)
set(DEP_VERSION 2.0)
set(OTHER_REV v1.0.0)
message([=[set(DEP_REV v1.2)]=])
#[[set(DEP_REV v1.3)]]
"#;
    let declare = "FetchContent_Declare(dep GIT_TAG ${DEP_REV})";
    let args = ["--select", "CMAKE", "--strict", PATH];
    for (revision, status) in [
        ("set(DEP_REV v2.0)", 0),
        ("set(DEP_REV v1.10.2)", 1),
        ("set(DEP_REV main)", 2),
        ("set(DEP_REV ${TAG})", 2),
        ("set(DEP_REV v2.0-rc1)", 2),
        ("set(DEP_REV v2.0)\nset(DEP_REV v1.1)", 2),
        ("function(f)\nset(DEP_REV v1.0.0)\nendfunction()", 2),
    ] {
        fs::write(&path, format!("{prefix}{revision}\n{declare}\n")).unwrap();
        check(root, &args, status);
    }
    fs::write(&path, format!("{prefix}set(DEP_REV v1.2)\n# {declare}\n")).unwrap();
    check(root, &args, 0);
}

#[test]
fn core_discovery_links_both_files_and_only_raises_a_confirmed_floor() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("cmake")).unwrap();
    let deps = root.join(PATH);
    let project = root.join("pyproject.toml");
    let source = r#"# π
set(OTHER_MINIMUM_VERSION 9)
set(OTHER_REV main)
FetchContent_Declare(other GIT_TAG ${OTHER_REV})
set(MQT_CORE_MINIMUM_VERSION "3.9.4" CACHE STRING "Installed version")
set(MQT_CORE_REV "0123456789abcdef0123456789abcdef01234567" # tag=v3.10.0
  CACHE STRING "Fallback")
FetchContent_Declare(mqt-core GIT_TAG "${MQT_CORE_REV}" SYSTEM
                     EXCLUDE_FROM_ALL FIND_PACKAGE_ARGS "${MQT_CORE_MINIMUM_VERSION}")
"#
    .replace('\n', "\r\n");
    fs::write(&deps, &source).unwrap();
    let requires = |spec: &str| {
        fs::write(
            &project,
            format!("[build-system]\nrequires = ['MQT.Core{spec}']\n"),
        )
        .unwrap()
    };
    requires("~=3.10.0");
    for path in [PATH, "cmake", "pyproject.toml"] {
        let report = check_json(root, &["--select", "CORE103", "--strict", "--fix", path], 1);
        assert_eq!(report["skipped"], serde_json::json!([]));
        assert_eq!(report["diagnostics"][0]["primary"]["line"], 5);
        assert_eq!(report["diagnostics"][0]["related"]["line"], 2);
    }
    assert_eq!(fs::read_to_string(&deps).unwrap(), source);
    let migrate = [
        "--select",
        "CORE103",
        "--fix",
        "--allow-migration",
        "CORE103",
        "pyproject.toml",
    ];
    for spec in ["==3.9.3", "~=3.11.0", "==3.10.*", "~=3.10.1", "~=4.1.0"] {
        requires(spec);
        check(root, &migrate, 1);
        assert_eq!(fs::read_to_string(&deps).unwrap(), source);
    }
    for spec in ["==3.9.4", "==3.9.5", "~=3.9.0", "==3.9.*", ">=3.10"] {
        requires(spec);
        check(root, &migrate, 0);
    }
    requires("~=3.10.0");
    check(root, &migrate, 0);
    assert_eq!(
        fs::read_to_string(&deps).unwrap(),
        source.replace("3.9.4", "3.10.0")
    );
    for other in [
        source.replace("FIND_PACKAGE_ARGS", "SOURCE_SUBDIR"),
        source.replace("mqt-core", "vendor"),
        source.replace("MINIMUM_VERSION}\"", "MINIMUM_VERSION}\" EXACT"),
    ] {
        fs::write(&deps, &other).unwrap();
        check(root, &migrate, 0);
        assert_eq!(fs::read_to_string(&deps).unwrap(), other);
    }
    fs::write(&deps, &source).unwrap();
    for path in [PATH, "pyproject.toml"] {
        fs::write(
            root.join("mqt-checks.toml"),
            format!("[per-file-ignores]\n'{path}' = ['CORE103']\n"),
        )
        .unwrap();
        check(root, &migrate, 0);
    }
    assert_eq!(fs::read_to_string(&deps).unwrap(), source);
}

#[test]
fn follows_the_sdk_pin_from_either_cmake_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let setup = "cmake/SetupMLIR.cmake";
    let install = "cmake/InstallMLIR.cmake";
    let series = r#"set(MQT_MLIR_MIN_VERSION "23.1" CACHE STRING "series")"#;
    let include = r#"include("${CMAKE_CURRENT_LIST_DIR}/InstallMLIR.cmake")"#;
    let pin = r#"set(MQT_CORE_MLIR_VERSION "22.1.8" CACHE STRING "sdk")"#;
    fs::create_dir(root.join("cmake")).unwrap();
    fs::write(root.join(setup), format!("{series}\n{include}")).unwrap();
    let incomplete = check_json(root, &["--select", "CORE104", setup], 0);
    assert!(incomplete["skipped"][0].as_str().unwrap().contains(install));
    fs::write(root.join(install), pin).unwrap();
    for target in [setup, install] {
        let report = check_json(root, &["--select", "CORE104", "--strict", target], 1);
        let finding = &report["diagnostics"][0];
        assert_eq!(finding["primary"]["path"], setup);
        assert_eq!(finding["related"]["path"], install);
    }
    let wrapped = include
        .replace('(', "(\n  ")
        .replace(')', " # split installer\n)");
    fs::write(root.join(setup), format!("{series}\n{wrapped}")).unwrap();
    check(root, &["--select", "CORE104", "--strict", install], 1);
    for other in [
        include.replace(')', " OPTIONAL)"),
        format!("# {include}"),
        format!("if(DEV)\n{include}\nendif()"),
        format!("{include}\nunset(MQT_CORE_MLIR_VERSION)"),
    ] {
        fs::write(root.join(setup), format!("{series}\n{other}")).unwrap();
        check(root, &["--select", "CORE104", install], 0);
    }
}

#[test]
fn edits_only_an_unambiguous_table_default_from_consistent_cache_settings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let setup = "cmake/SetupMLIR.cmake";
    let guide = root.join("docs/installation.md");
    fs::create_dir(root.join("cmake")).unwrap();
    fs::create_dir(root.join("docs")).unwrap();
    let cache = concat!(
        r#"set(MQT_MLIR_MIN_VERSION "23.1" CACHE STRING "series")"#,
        "\n",
        r#"set(MQT_CORE_MLIR_VERSION 23.1.8 CACHE STRING "sdk")"#,
        "\n",
    );
    let table = "Setting | Default\r\n--- | ---\r\n`MQT_CORE_MLIR_VERSION` | `23.1.7`\r\n";
    let text = format!("Clang 23.1.7\r\n\r\n```markdown\r\n{table}```\r\n\r\n{table}");
    fs::write(&guide, &text).unwrap();
    let args = ["--select", "CORE105", "--fix", setup];
    for ambiguous in [
        format!("if(DEV)\n{cache}endif()\n"),
        format!("{cache}unset(MQT_CORE_MLIR_VERSION)"),
        cache.replace("23.1.8", "${pin}"),
        cache.replace("23.1.8", "22.1.8"),
        format!("{cache}{cache}"),
    ] {
        fs::write(root.join(setup), ambiguous).unwrap();
        check(root, &args, 0);
        assert_eq!(fs::read_to_string(&guide).unwrap(), text);
    }
    fs::write(root.join(setup), cache).unwrap();
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&guide).unwrap(),
        format!(
            "{}{}",
            text.strip_suffix(table).unwrap(),
            table.replace("23.1.7", "23.1.8")
        )
    );
    for ignored in [
        format!("{text}\r\n{table}"),
        table.replace("Default", "Example"),
    ] {
        fs::write(&guide, &ignored).unwrap();
        check(root, &args, 0);
        assert_eq!(fs::read_to_string(&guide).unwrap(), ignored);
    }
}

#[test]
fn migrates_the_installer_and_sdk_together_only_for_a_literal_recipe() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let setup = "cmake/SetupMLIR.cmake";
    let docker = root.join(".devcontainer/Dockerfile");
    fs::create_dir(root.join("cmake")).unwrap();
    fs::create_dir(root.join(".devcontainer")).unwrap();
    let url = "https://github.com/munich-quantum-software/setup-mlir/archive/";
    let new = "a".repeat(40);
    let old = "b".repeat(40);
    let cache = format!(
        r#"set(MQT_MLIR_MIN_VERSION "23.1" CACHE STRING "series")
set(MQT_CORE_MLIR_VERSION "23.1.8" CACHE STRING "sdk")
FetchContent_Declare(setup_mlir URL "{url}{new}.tar.gz")
"#
    );
    let recipe = format!(
        "RUN curl -fsSL {url}{old}.tar.gz | tar -xz -C /sdk --strip-components=1\r\nRUN bash /sdk/installation/setup-mlir.sh -v 23.1.7 -p /opt/llvm -a OFF\r\n"
    );
    fs::write(root.join(setup), &cache).unwrap();
    fs::write(&docker, &recipe).unwrap();
    check(root, &["--select", "CORE106", "--fix", setup], 1);
    assert_eq!(fs::read_to_string(&docker).unwrap(), recipe);
    let args = [
        "--select",
        "CORE106",
        "--fix",
        "--allow-migration",
        "CORE106",
        setup,
    ];
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&docker).unwrap(),
        recipe.replace(&old, &new).replace("23.1.7", "23.1.8")
    );
    for input in [
        recipe.repeat(2),
        recipe.replace("23.1.7", "$VERSION"),
        recipe.replace("bash /sdk", "bash /other"),
        format!("RUN cat <<EOF\n{recipe}EOF\n"),
        format!("RUN echo \\\n# example\n{recipe}"),
    ] {
        fs::write(&docker, &input).unwrap();
        check(root, &args, 0);
        assert_eq!(fs::read_to_string(&docker).unwrap(), input);
    }
}

#[test]
fn renovate_only_edits_standalone_annotations_with_a_matching_pin_and_preset() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("cmake")).unwrap();
    let file = root.join(PATH);
    let input = r#"set(EXAMPLE [=[
#renovate: datasource=github-tags depName=other/example
]=])
#renovate: datasource = github-tags depName=demo/lib

set(LIB_REV
    "0123456789abcdef0123456789abcdef01234567" # tag=v1.2.3
    CACHE STRING "Revision")
# renovate: datasource=github-releases depName=demo/other
set(OTHER_TAG main)
"#
    .replace('\n', "\r\n");
    fs::write(&file, &input).unwrap();
    let run = |arg, status| {
        check(
            root,
            &[
                "--select",
                "REN101",
                "--json",
                "--fix",
                "--allow-migration",
                "REN101",
                arg,
            ],
            status,
        )
    };
    run(".", 0);
    fs::write(root.join("renovate.json5"), r#"{extends: ["config:recommended", "github>munich-quantum-toolkit/templates//renovate/cmake"]}"#).unwrap();
    let report = parse_json(&run("renovate.json5", 1));
    let remaining = report["diagnostics"].as_array().unwrap();
    assert_eq!(remaining.len(), 1);
    assert!(remaining[0]["replacement"].is_null());
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        input
            .replace("#renovate: datasource = ", "# renovate: datasource=")
            .replace("\r\n\r\n", "\r\n")
    );
    fs::write(root.join("renovate.json"), "{}").unwrap();
    run(PATH, 0);
}

#[test]
fn renovate_matches_only_unique_in_scope_fetch_revisions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("cmake")).unwrap();
    fs::write(
        root.join("renovate.json"),
        r#"{"extends":["github>munich-quantum-toolkit/templates//renovate/cmake"]}"#,
    )
    .unwrap();
    let file = root.join(PATH);
    let pin = r#"# renovate: datasource=github-tags depName=old/repo
set(DEP_REV "0123456789abcdef0123456789abcdef01234567" # tag=v1.2.3
    CACHE STRING "Revision")
set(OWNER "demo" CACHE STRING "Owner")
"#;
    let git = "FetchContent_Declare(lib GIT_REPOSITORY https://github.com/${OWNER}/lib.git GIT_TAG ${DEP_REV})\n";
    let url = "set(URL https://github.com/demo/lib/archive/${DEP_REV}.tar.gz)\nFetchContent_Declare(lib URL ${URL})\n";
    let verify = |before: String, after: String| {
        fs::write(&file, before).unwrap();
        check(
            root,
            &[
                "--select",
                "REN",
                "--fix",
                "--allow-migration",
                "REN101",
                "--allow-migration",
                "REN102",
                PATH,
            ],
            0,
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), after);
    };
    for fetch in [git, url] {
        let source = format!("{pin}{fetch}");
        verify(
            source.replace("# renovate:", "#renovate:"),
            source.replace("old/repo", "demo/lib"),
        );
        for unchanged in [
            source.replace("old/repo", "DEMO/LIB"),
            format!("{pin}unset(DEP_REV)\n{fetch}"),
            format!("if(FALSE)\n{pin}endif()\n{fetch}"),
            format!("{source}{}", git.replace("lib.git", "mirror.git")),
            source.replace("github.com", "example.org"),
        ] {
            verify(unchanged.clone(), unchanged);
        }
    }
}
