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
fn rst_pages_are_independent_of_waivers_and_project_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for path in [
        "docs/fixtures",
        "docs/_build",
        "vendor",
        "doc/vendor",
        "docs/generated",
    ] {
        let folder = root.join(path);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("example.rst"), "Example").unwrap();
    }
    check(root, &["--select", "DOC", "--strict"], 0);
    for name in ["docs/b.rst", "doc/a.RST"] {
        fs::write(root.join(name), "Title\n=====\n").unwrap();
    }
    for (path, count) in [(".", 2), ("docs", 1), ("./doc/a.RST", 1)] {
        let report = check_json(root, &["--select", "DOC", "--fix", "--strict", path], 1);
        let found = report["diagnostics"].as_array().unwrap();
        assert_eq!(found.len(), count);
        assert!(
            found
                .iter()
                .all(|d| d["code"] == "DOC108" && d["replacement"].is_null())
        );
    }
    fs::write(
        root.join("mqt-checks.toml"),
        "exclude=['doc/a.RST']\n[severity]\nDOC108='warning'",
    )
    .unwrap();
    let report = check_json(root, &["--select", "DOC108"], 0);
    let [item] = report["diagnostics"].as_array().unwrap().as_slice() else {
        panic!()
    };
    assert_eq!(item["primary"]["path"], "docs/b.rst");
    assert_eq!(item["severity"], "warning");
}

#[test]
fn waive_pc170_only_after_the_last_rst_page_is_converted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("pyproject.toml");
    let source = "# π\r\n[tool.repo-review.ignore]  # plugins\r\nPC160 = 'mirror'\r\n";
    fs::write(&project, source).unwrap();
    fs::create_dir(root.join("docs")).unwrap();
    let page = root.join("docs/page.rst");
    fs::write(&page, "Example").unwrap();
    let args = [
        "--select",
        "DOC101",
        "--fix",
        "--allow-migration",
        "DOC101",
        "pyproject.toml",
    ];
    check(root, &args, 0);
    assert_eq!(fs::read_to_string(&project).unwrap(), source);
    fs::rename(&page, page.with_extension("md")).unwrap();
    check(root, &args, 0);
    check(root, &args, 0);
    assert_eq!(
        fs::read_to_string(&project).unwrap(),
        source.replace(
            "'mirror'",
            "'mirror'\r\nPC170 = \"Documentation uses MyST Markdown\""
        )
    );
    fs::write(
        &project,
        "[tool.repo-review]\nignore = { PC160 = 'mirror' }\n",
    )
    .unwrap();
    let report = check_json(root, &args, 1);
    assert!(report["diagnostics"][0]["replacement"].is_null());
    fs::write(&project, "[tool.unrelated]\n").unwrap();
    check(root, &args, 0);
    assert_eq!(fs::read_to_string(&project).unwrap(), "[tool.unrelated]\n");
}

#[test]
fn doc102_edits_are_local_previewable_and_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.md");
    let source = concat!(
        "π [a](https://arxiv.org/pdf/2311.03454v2.pdf) and [b](https://arxiv.org/html/quant-ph/0208043)\r\n",
        "![See [paper](https://arxiv.org/pdf/1905.06903)](plot.png)\r\n",
        "[figure](https://arxiv.org/html/1905.06903v3#S0.F3)\r\n",
        "[download PDF](https://arxiv.org/pdf/1905.06903)\r\n",
        "[label](https://arxiv.org/pdf/1905.06903?x=3)\r\n",
        "`[sample](https://arxiv.org/pdf/1905.06903)`\r\n",
        "```\r\n[example](https://arxiv.org/pdf/1905.06903)\r\n```\r\n",
    );
    fs::write(&path, source).unwrap();
    let report = check_json(dir.path(), &["--select", "DOC102", "a.md", "a.md"], 1);
    let json = &report["diagnostics"];
    assert_eq!(json.as_array().unwrap().len(), 2);
    assert_eq!(json[0]["primary"]["column"], 7);
    assert_eq!(json[0]["primary"]["bytes"]["start"], 7);
    let diff = check(dir.path(), &["--select", "DOC102", "--diff", "a.md"], 1);
    assert!(diff.contains("arxiv.org/abs/2311.03454v2"));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let expected = source
        .replace("pdf/2311.03454v2.pdf", "abs/2311.03454v2")
        .replace("html/quant-ph", "abs/quant-ph");
    for _ in 0..2 {
        check(dir.path(), &["--select", "DOC102", "--fix", "a.md"], 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
}

#[test]
fn shell_extras_use_literal_arguments_and_static_project_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let meta = root.join("pyproject.toml");
    let doc = "docs/setup.md";
    fs::create_dir(root.join("docs")).unwrap();
    let guide = r#"π `uv add other[name] MQT.demo[qt_api,bad]`
```console
$ python3 -m pip install -e .[local] # demo[example]
uv pip install "mqt-demo[qt-api]" 'other[test]'
```
```python
pip install mqt-demo[example]
```
![Install `uv add mqt-demo[omitted]`](help.png)
`uv add --group test mqt-demo[example]` and `uv add ${pkg}[example]`
"#
    .replace('\n', "\r\n");
    fs::write(root.join(doc), &guide).unwrap();
    fs::write(
        &meta,
        "[project]\nname='mqt-demo'\n[project.optional-dependencies]\n'QT.api'=[]",
    )
    .unwrap();
    let issues = |file: &str| {
        let report = check_json(root, &["--select", "DOC104", "--strict", file], 1);
        assert_eq!(report["inputs"], serde_json::json!([doc, "pyproject.toml"]));
        report["diagnostics"].clone()
    };
    let result = issues(doc);
    assert_eq!(issues("pyproject.toml"), result);
    assert_eq!(result.as_array().unwrap().len(), 1);
    let bytes = &result[0]["primary"]["bytes"];
    let at = guide.find("bad").unwrap();
    assert_eq!(bytes, &serde_json::json!({"start":at,"end":at+3}));
    check(root, &["--select", "DOC103,DOC104", "--fix", doc], 1);
    assert_eq!(
        fs::read_to_string(root.join(doc)).unwrap(),
        guide
            .replace("other[name]", "\"other[name]\"")
            .replace("MQT.demo[qt_api,bad]", "\"MQT.demo[qt_api,bad]\"")
            .replace(".[local]", "\".[local]\"")
    );
    fs::write(
        meta,
        "[project]\nname='mqt-demo'\ndynamic=['optional-dependencies']",
    )
    .unwrap();
    check(root, &["--select", "DOC103,DOC104", "--strict"], 0);
}

#[test]
fn documented_selectors_stop_at_the_child_command() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let page = root.join("AGENTS.md");
    let source = r#"Install with `uv sync --extra=Test_Base`.

```console
$ python -m pip install -e . --group TEST_base
uv pip install --group sim
uv run --python 3.14 --no-dev --group sim pytest --group other
uv export --only-group "Test_Base"
uv check --only-group unknown
uv run python -m demo --group child
uv run --module my_pkg --group child
uv run -- tool --extra child
uv run --project ../demo --extra foreign tool
uv run --extra foreign -s other.py
uv sync --group wrong --directory=../other
uv sync --group "$variable"
uv add --group new-group tool
echo "uv sync --group unrelated"
```

![Skip `uv sync --group alt`](image.png)
"#
    .replace('\n', "\r\n");
    fs::write(&page, &source).unwrap();
    fs::write(root.join("pyproject.toml"),"[project]\nname='demo'\n[project.optional-dependencies]\nsim=[]\n[dependency-groups]\ntest-base=[]\n").unwrap();
    let args = [
        "--select",
        "DOC109",
        "--strict",
        "--fix",
        "--allow-migration",
        "DOC109",
    ];
    let result = check_json(root, &[&args[..3], &["pyproject.toml"]].concat(), 1);
    let diagnostics = result["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 6);
    let report = check_json(root, &[&args[..], &["AGENTS.md"]].concat(), 1);
    let remaining = report["diagnostics"].as_array().unwrap();
    assert_eq!(remaining.len(), 2);
    assert!(remaining.iter().all(|d| d["replacement"].is_null()));
    assert_eq!(
        fs::read_to_string(&page).unwrap(),
        source
            .replace("--extra=Test_Base", "--group=test-base")
            .replace("TEST_base", "test-base")
            .replace("Test_Base", "test-base")
            .replace("--group sim pytest", "--extra sim pytest")
    );
}

#[test]
fn documented_commands_follow_only_their_own_metadata_and_stage() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let presets = "CMakePresets.json";
    let project = "pyproject.toml";
    let instructions = root.join("AGENTS.md");
    let config = r#"{
        "configurePresets":[{"name":"release"}],
        "buildPresets":[{"name":"release","hidden":true}],
        "testPresets":[{"name":"test"},{"name":"TEST"}]
    }"#;
    let text = r#"Install `uv add "demo[old]"`.

```sh
$ cmake --preset='Release'
cmake --build --preset release
ctest --preset Test
ctest --preset "$preset"
cmake --preset other -S nested
wrapper cmake --preset other
```

![Example `cmake --preset unseen`](example.svg)

```text
cmake --preset other
```
"#
    .replace('\n', "\r\n");
    fs::write(root.join(presets), config).unwrap();
    fs::write(root.join(project), "[project]\nname='demo'").unwrap();
    fs::write(&instructions, &text).unwrap();
    for (input, total) in [
        (project, 1),
        (presets, 3),
        ("AGENTS.md", 4),
        ("mqt-checks.toml", 4),
    ] {
        let report = check_json(root, &["--select", "DOC104,CMAKE103", input], 1);
        assert_eq!(report["diagnostics"].as_array().unwrap().len(), total);
    }
    check(
        root,
        &[
            "--select",
            "CMAKE103",
            "--fix",
            "--allow-migration",
            "CMAKE103",
            presets,
        ],
        1,
    );
    assert_eq!(
        fs::read_to_string(&instructions).unwrap(),
        text.replace("'Release'", "'release'")
    );
    fs::write(root.join(presets), r#"{"include":["other.json"]}"#).unwrap();
    check(root, &["--select", "CMAKE103"], 0);
}

#[test]
fn minimum_migrations_only_raise_explicit_project_requirements() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let readme = root.join("README.md");
    let python = "pyproject.toml";
    let cmake = "CMakeLists.txt";
    fs::create_dir(root.join("docs")).unwrap();
    fs::write(root.join("docs/history.md"), [0xff]).unwrap();
    fs::write(
        root.join(python),
        "[project]\nrequires-python = '>=3.11.5'\n",
    )
    .unwrap();
    fs::write(
        root.join(cmake),
        "# cmake_minimum_required(VERSION 4.0)\ncmake_minimum_required( VERSION \"3.28...4.5\" )\n",
    )
    .unwrap();
    let source = r#"This package requires **Python 3.11 or newer**.

Building from source needs CMake
3.24 or later.

Use Python >=3.12 and CMake 3.28 or newer.

A dependency needs Python 3.9 or later.

> CMake 3.18 or later

Python >=3.8,<3.10

Python >=3.8rc1

Use `Python 3.10 or later` with [CMake 3.20 or newer](example.md).

```text
Python 3.7 or later
```
"#
    .replace('\n', "\r\n");
    fs::write(&readme, &source).unwrap();
    let args = [
        "--select",
        "CMAKE104,DOC105",
        "--strict",
        "--fix",
        "--allow-migration",
        "CMAKE104,DOC105",
    ];
    check(root, &[args.as_slice(), &[python]].concat(), 0);
    let aligned = source.replace("3.11 or", "3.11.5 or");
    assert_eq!(fs::read_to_string(&readme).unwrap(), aligned);
    check(root, &[args.as_slice(), &[cmake]].concat(), 0);
    assert_eq!(
        fs::read_to_string(&readme).unwrap(),
        aligned.replace("3.24", "3.28")
    );

    fs::write(&readme, &source).unwrap();
    fs::write(
        root.join(python),
        "[project]\nrequires-python = '>=3.11.5,<4'\n",
    )
    .unwrap();
    fs::write(
        root.join(cmake),
        "if(BUILD)\ncmake_minimum_required(VERSION 3.28)\nendif()\n",
    )
    .unwrap();
    check(root, &args, 0);
    assert_eq!(fs::read_to_string(&readme).unwrap(), source);
}

#[test]
fn readthedocs_badges_need_the_matching_package_and_subproject() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let readme = root.join("README.md");
    let project = root.join("pyproject.toml");
    let badge = "[![Docs](https://img.shields.io/readthedocs/demo?logo=readthedocs&style=flat-square)](https://mqt.readthedocs.io/projects/demo/)";
    let other = badge.replace("/projects/demo/", "/projects/other/");
    let quoted = format!("\r\n\r\n```markdown\r\n{badge}\r\n```\r\n{other}");
    fs::write(&readme, format!("π {badge}{quoted}")).unwrap();
    let args = [
        "--select",
        "DOC106",
        "--fix",
        "--allow-migration",
        "DOC106",
        "pyproject.toml",
    ];
    fs::write(&project, "[project]\nname = 'demo-docs'").unwrap();
    check(root, &args, 0);
    fs::write(&project, "[project]\nname = 'mqt.demo'").unwrap();
    let report = check_json(root, &args[..3], 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(report["diagnostics"][0]["primary"]["path"], "README.md");
    check(root, &args, 0);
    let fixed = badge.replace("readthedocs/demo", "readthedocs/mqt-demo");
    assert_eq!(
        fs::read_to_string(&readme).unwrap(),
        format!("π {fixed}{quoted}")
    );
    check(root, &["--select", "DOC106", "README.md"], 0);
}

#[test]
fn badges_follow_the_linked_project_even_when_copied_from_another_repo() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("pyproject.toml"), "[project]\nname = 'mqt-demo'").unwrap();
    let readme = root.join("README.md");
    let source = "[![Docs](https://img.shields.io/readthedocs/mqtdemo.svg)](https://mqt.readthedocs.io/projects/demo/en/latest/)\n[![Device](https://img.shields.io/readthedocs/other/stable?logo=docs)](https://demo-device.readthedocs.io/stable/)\n";
    fs::write(&readme, source).unwrap();
    check(
        root,
        &["--select", "DOC106", "--fix", "--allow-migration", "DOC106"],
        0,
    );
    assert_eq!(
        fs::read_to_string(readme).unwrap(),
        source
            .replace("/mqtdemo", "/mqt-demo")
            .replace("/other/", "/demo-device/")
    );
}

#[test]
fn package_readme_links_resolve_outside_the_repository() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("README.md");
    let source = r#"π [upgrade](./UPGRADING.md#400) ![alt [x](a.md)](figure.png)
<a title="href='bogus'" href="LICENSE">License</a>

<picture>
<!-- <img src="draft.jpg"> -->
<img width="300"
     src='media/main.png'>
</picture>

[here](#local) [ok](https://example.org) `[x](doc.md)`
"#
    .replace("\n", "\r\n");
    fs::write(&path, &source).unwrap();
    let project = root.join("pyproject.toml");
    let meta = "[project]\nreadme = { file = 'README.md', content-type = 'text/markdown' }\n";
    fs::write(&project, meta).unwrap();
    let fix = |file| ["--select", "DOC107", "--fix", file];
    let report = check_json(root, &fix("pyproject.toml"), 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 4);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let home = "https://github.com/acme/demo";
    fs::write(
        &project,
        format!(
            "{meta}[project.urls]\nRepository='{home}'\nGitHub='https://github.com/acme/other'\n"
        ),
    )
    .unwrap();
    let report = check_json(root, &fix("README.md"), 1);
    assert!(report["changed"].as_array().unwrap().is_empty());
    fs::write(
        &project,
        format!("{meta}[project.urls]\nHomepage='{home}'\n"),
    )
    .unwrap();
    check(root, &fix("README.md"), 0);
    let raw = "https://raw.githubusercontent.com/acme/demo/main";
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source
            .replace("./UPGRADING.md", &format!("{home}/blob/main/UPGRADING.md"))
            .replace("figure.png", &format!("{raw}/figure.png"))
            .replace("LICENSE", &format!("{home}/blob/main/LICENSE"))
            .replace("media/main.png", &format!("{raw}/media/main.png"))
    );
    fs::write(
        &path,
        "[preview](../file.md) [local][id]\n\n[id]: docs/file.md\n",
    )
    .unwrap();
    let report = check_json(root, &fix("README.md"), 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 2);
    assert!(report["changed"].as_array().unwrap().is_empty());
    fs::write(&project, "[project]\nreadme = 'OTHER.md'\n").unwrap();
    check(root, &["--select", "DOC107"], 0);
}
