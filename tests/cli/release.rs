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
fn rel101_leaves_ambiguous_pr_targets_for_review_after_other_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("CHANGELOG.md");
    let source = concat!(
        "[Paper](https://arxiv.org/pdf/2311.03454.pdf)\n\n",
        "See [#665].\n\n",
        "[#665]: https://github.com/munich-quantum-toolkit/qcec/pull/663\n",
        "[#12]: https://github.com/elsewhere/example/issues/21\n",
        "\n```markdown\n[#1]: https://github.com/munich-quantum-toolkit/qcec/pull/2\n```\n",
    );
    fs::write(&path, source).unwrap();
    fs::write(root.join("README.md"), source).unwrap();
    let report = check_json(root, &["--select", "REL101"], 1);
    assert_eq!(report["inputs"], serde_json::json!(["CHANGELOG.md"]));
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
    let result = check(
        root,
        &[
            "--select",
            "ALL",
            "--fix",
            "--allow-migration",
            "DOC102",
            "--json",
            "CHANGELOG.md",
        ],
        1,
    );
    let fixed = source.replace("pdf/2311.03454.pdf", "abs/2311.03454");
    assert_eq!(fs::read_to_string(path).unwrap(), fixed);
    let after = parse_json(&result);
    let remaining = &after["diagnostics"][0];
    assert_eq!(remaining["code"], "REL101");
    assert!(remaining["replacement"].is_null());
    assert_eq!(
        remaining["primary"]["bytes"]["start"],
        fixed.find("663").unwrap()
    );
}

#[test]
fn release_references_use_active_markdown_and_unambiguous_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("UPGRADING.md");
    let source = r#"- ([#42], [#42]) ([**@Ada]) ([@bob]) ([@unknown]) ([**@both])
- [#1](https://example.org) [#2][] [escaped][#3] ![#4] `[#5]` \[#6]
- ![Example ![nested [#9]](nested.png) [@Ada]](credit.png)
<!-- [#7] -->

```markdown
[#8] [@bob]
```

[**@ada**]: https://github.com/Ada
[**@bob**]: https://github.com/other
[@both]: https://github.com/both
[**@both**]: https://github.com/both
"#
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let args = ["--select", "REL104,REL105", "--fix"];
    let report = check_json(dir.path(), &args, 1);
    let codes: Vec<_> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["REL104", "REL104", "REL105", "REL105", "REL105"]);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        source.replace("[**@Ada]", "[**@Ada**]")
    );
}

#[test]
fn release_link_fixes_preserve_rendered_text_and_defer_migrations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("UPGRADING.md");
    let header = "π [#2] by [**@zed**] and [#12] by [**@Ada**].\r\n\r\n[Paper](https://arxiv.org/pdf/2311.03454)\r\n\r\n<!-- PR links -->\r\n\r\n";
    let p2 = "[#2]: https://github.com/munich-quantum-software/ibm-qdmi-device/pull/2";
    let p12 = "[#12]: https://github.com/munich-quantum-software/ibm-qdmi-device/pull/12";
    let section = "\r\n\r\n<!-- Contributor -->\r\n\r\n";
    let zed = "[**@zed**]: https://github.com/zed";
    let ada = "[**@Ada**]: https://github.com/Ada/";
    let original = format!("{header}{p2}\r\n{p12}{section}{zed}\r\n{ada}");
    let expected = format!("{header}{p12}\r\n{p2}{section}{ada}\r\n{zed}");
    fs::write(&path, &original).unwrap();
    let patch = check(root, &["--select", "REL", "--diff"], 1);
    assert!(patch.contains(&format!("+{p12}")) || patch.contains(&format!("+{p2}")));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let report = check_json(root, &["--select", "ALL", "--fix"], 1);
    assert_eq!(report["changed"], serde_json::json!(["UPGRADING.md"]));
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(report["diagnostics"][0]["code"], "DOC102");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    assert!(pulldown_cmark::Parser::new(&original).eq(pulldown_cmark::Parser::new(&expected)));
    assert!(check(root, &["--select", "REL", "--diff"], 0).is_empty());
    check(
        root,
        &["--select", "ALL", "--fix", "--allow-migration", "DOC102"],
        0,
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        expected.replace("/pdf/", "/abs/")
    );
}

#[test]
fn rel102_limits_the_edit_to_the_out_of_order_lines() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CHANGELOG.md");
    let header = "<!-- PR links (sorted by PR number in descending order) -->\n\n";
    let tail =
        "[**@abc123**]: https://github.com/munich-quantum-toolkit/core/pull/42/commits/abc123\n";
    let line = |n| format!("[#{n}]: https://github.com/munich-quantum-toolkit/core/pull/{n}\n");
    let lines = |ids: [u32; 4]| ids.map(line).concat();
    let original = format!("{header}{}{tail}", lines([30, 9, 10, 1]));
    fs::write(&path, original).unwrap();
    let report = check_json(dir.path(), &["--select", "REL102"], 1);
    assert_eq!(
        report["diagnostics"][0]["replacement"],
        format!("{}{}", line(10), line(9)).trim_end()
    );
    check(dir.path(), &["--select", "REL", "--fix"], 0);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        format!("{header}{}{tail}", lines([30, 10, 9, 1]))
    );
}

#[test]
fn release_link_fixes_skip_ambiguous_or_literal_sections() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CHANGELOG.md");
    let block = concat!(
        "<!-- PR links -->\n\n",
        "[#1]: https://github.com/munich-quantum-toolkit/core/pull/1\n",
        "[#2]: https://github.com/munich-quantum-toolkit/core/pull/2\n",
    );
    let mismatch = concat!(
        "<!-- Contributors -->\n\n",
        "[**@zed**]: https://github.com/other\n",
        "[**@abc**]: https://github.com/abc\n"
    );
    for source in [
        format!("```markdown\n{block}```\n"),
        format!("{block}[#1]: https://github.com/munich-quantum-toolkit/core/pull/1\n"),
        block.replacen("/core/", "/nox/", 1),
        block.replace("<!-- PR links -->", "<!-- Historical PR links -->"),
        block.replace("pull/2", "pull/2#discussion"),
        block.replace("pull/1", "pull/1 \"title\""),
        block.replace("pull/2", "pull/2\n  \"multi-line title\""),
        mismatch.into(),
        block.replace("PR links", "PR links (ascending)"),
        block.replace("<!-- PR links -->", ""),
        block.replace("1\n[#2", "1\r\n[#2"),
    ] {
        fs::write(&path, &source).unwrap();
        check(dir.path(), &["--select", "REL", "--fix"], 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
}

#[test]
fn release_links_support_other_projects_and_plain_logins() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CHANGELOG.md");
    let header = "<!-- pull request links -->\n\n";
    let p1 = "[#1]:  https://github.com/elsewhere/my-project/pull/1";
    let p2 = "[#2]: https://github.com/elsewhere/my-project/pull/2/";
    let section = "\n\n<!-- Contributor links -->\n\n";
    let zed = "[@Zed]: https://github.com/zed";
    let ada = "[@ada]: https://github.com/Ada";
    fs::write(&path, format!("{header}{p1}\n{p2}{section}{zed}\n{ada}")).unwrap();
    check(dir.path(), &["--select", "REL", "--fix"], 0);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        format!("{header}{p2}\n{p1}{section}{ada}\n{zed}")
    );
}

#[test]
fn rel106_repairs_can_enable_sorting_in_the_same_patch() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("CHANGELOG.md");
    let header = "<!-- PR links -->\n\n";
    let p1 = "[#1]: https://github.com/elsewhere/tool/pulls/1/\n";
    let p2 = "[#2]: https://github.com/elsewhere/tool/pull/2\n";
    let original = format!("{header}{p1}{p2}");
    let corrected = p1.replace("/pulls/", "/pull/");
    fs::write(&path, &original).unwrap();
    let patch = check(root, &["--select", "REL", "--diff"], 1);
    assert!(patch.contains(&format!("-{p1} {p2}+{corrected}")));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    check(root, &["--select", "REL", "--fix"], 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        format!("{header}{p2}{corrected}")
    );
    assert!(check(root, &["--select", "REL", "--diff"], 0).is_empty());

    fs::write(&path, &original).unwrap();
    check(root, &["--select", "REL106", "--fix"], 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        format!("{header}{corrected}{p2}")
    );
}

#[test]
fn rel106_preserves_unrelated_urls_and_ambiguous_destinations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("UPGRADING.md");
    let source = concat!(
        "[#1]: https://github.com/org//pulls/1\n",
        "[#2]: https://github.com/org/pulls/pulls/3\n",
        "[#3]: https://github.com/org/tool/pulls\n",
        "[#4]: https://github.com/org/tool/issues/4\n",
        "[#5]: https://github.com/org/tool/pulls/5#fragment\n\n",
        "~~~\n[#6]: https://github.com/org/tool/pulls/6\n~~~\n",
    );
    fs::write(&path, source).unwrap();
    let report = check_json(dir.path(), &["--select", "REL106", "--fix"], 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 2);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
}

#[test]
fn release_headings_need_definitions_only_for_shortcuts() {
    let dir = tempfile::tempdir().unwrap();
    let source = r#"## [Unreleased]

See [2.4.0] in the example.

### [2.3.0]
## [2.2.0](https://example.org)
## [2.1.0][old]
## [2.0.1] - 2026-12-24
## [2.0.0]
## [1.9.9]: First patch
##[1.9.8]

```markdown
## [1.0.0]
```

[unreleased]: https://example.org
[old]: https://example.org
[2.0.0]: https://example.org
"#
    .replace('\n', "\r\n");
    fs::write(dir.path().join("UPGRADING.md"), source).unwrap();
    let report = check_json(dir.path(), &["--select", "REL"], 1);
    let findings = report["diagnostics"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    for (finding, line) in findings.iter().zip([8, 10]) {
        assert_eq!(finding["code"], "REL107");
        assert_eq!(finding["primary"]["line"], line);
    }
}

#[test]
fn single_tag_comparisons_require_a_matching_version_and_explicit_migration() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("UPGRADING.md");
    let source = r#"[Unreleased]: https://github.com/mqt/demo/compare/v1.3.0
[1.3.0]: https://github.com/mqt/demo/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/mqt/demo/compare/v1.1.0
[1.1.0]: https://github.com/mqt/demo/compare/1.1.0
[1.0.0]: https://example.com/mqt/demo/compare/v1.0.0

```markdown
[0.1.0]: https://github.com/mqt/demo/compare/v0.1.0
```
"#
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let args = ["--select", "REL108", "--fix", "--allow-migration", "REL108"];
    let result = check_json(dir.path(), &args[..3], 1);
    assert_eq!(result["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(result["diagnostics"][0]["primary"]["line"], 4);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    check(dir.path(), &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("/compare/1.1.0", "/releases/tag/1.1.0")
    );
    assert_eq!(
        check_json(dir.path(), &args, 0)["changed"],
        serde_json::json!([])
    );
}
