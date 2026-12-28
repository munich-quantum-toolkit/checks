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
fn doc101_warns_once_and_obeys_both_file_selections() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let config = "pyproject.toml";
    let source = "# π\r\n[tool.repo-review.ignore]\r\nPC170 = 'Handled elsewhere'\r\n";
    fs::write(root.join(config), source).unwrap();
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
    for name in ["docs/b.rst", "docs/a.rst"] {
        fs::write(root.join(name), "Title\n=====\n").unwrap();
    }
    for path in [".", config, "docs", "./docs/a.rst"] {
        let output = check(
            root,
            &["--select", "ALL", "--fix", "--strict", "--json", path],
            0,
        );
        let report: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
        let d = &report["diagnostics"][0];
        assert_eq!(d["code"], "DOC101");
        assert_eq!(d["severity"], "warning");
        assert_eq!(d["primary"]["path"], config);
        assert_eq!(
            d["primary"]["bytes"]["start"],
            source.find("PC170").unwrap()
        );
        assert!(d["help"].as_str().unwrap().contains("docs/a.rst"));
        assert!(d["replacement"].is_null());
        assert_eq!(fs::read_to_string(root.join(config)).unwrap(), source);
    }
    fs::write(
        root.join("mqt-checks.toml"),
        "exclude=['docs/a.rst']\n[severity]\nDOC101='error'",
    )
    .unwrap();
    let output = check(root, &["--select", "DOC101", "--json"], 1);
    assert!(output.contains("docs/b.rst"));
    fs::write(
        root.join("mqt-checks.toml"),
        "[per-file-ignores]\n'pyproject.toml'=['DOC101']",
    )
    .unwrap();
    assert!(!check(root, &["--select", "DOC101", "--json"], 0).contains("PC170"));
    fs::write(root.join(config), source.replace("PC170", "PC160")).unwrap();
    check(root, &["--select", "DOC101", "--isolated", "--fix"], 0);
}

#[test]
fn doc102_edits_are_local_previewable_and_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.md");
    let source = concat!(
        "π [a](https://arxiv.org/pdf/2311.03454v2.pdf) and [b](https://arxiv.org/html/quant-ph/0208043)\r\n",
        "[figure](https://arxiv.org/html/1905.06903v3#S0.F3)\r\n",
        "[download PDF](https://arxiv.org/pdf/1905.06903)\r\n",
        "[label](https://arxiv.org/pdf/1905.06903?x=3)\r\n",
        "`[sample](https://arxiv.org/pdf/1905.06903)`\r\n",
        "```\r\n[example](https://arxiv.org/pdf/1905.06903)\r\n```\r\n",
    );
    fs::write(&path, source).unwrap();
    let before = check(
        dir.path(),
        &["--select", "DOC102", "--json", "a.md", "a.md"],
        1,
    );
    let report: serde_json::Value = serde_json::from_str(&before).unwrap();
    let json = &report["diagnostics"];
    assert_eq!(json.as_array().unwrap().len(), 2);
    assert_eq!(json[0]["primary"]["column"], 7);
    assert_eq!(json[0]["primary"]["bytes"]["start"], 7);
    let diff = check(dir.path(), &["--select", "DOC102", "--diff", "a.md"], 1);
    assert!(diff.contains("arxiv.org/abs/2311.03454v2"));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    check(dir.path(), &["--select", "DOC", "--fix", "a.md"], 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let expected = source
        .replace("pdf/2311.03454v2.pdf", "abs/2311.03454v2")
        .replace("html/quant-ph", "abs/quant-ph");
    for _ in 0..2 {
        check(
            dir.path(),
            &[
                "--select",
                "DOC102",
                "--fix",
                "--allow-migration",
                "DOC102",
                "a.md",
            ],
            0,
        );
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
        let out = check(root, &["--select", "DOC104", "--strict", "--json", file], 1);
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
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
        let out = check(root, &["--json", "--select", "DOC104,CMAKE103", input], 1);
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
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
