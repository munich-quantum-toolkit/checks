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

const PEOPLE: &str = "<!-- Contributor links (sorted alphabetically) -->";

#[test]
fn label_contributor_blocks_even_before_the_second_author() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CHANGELOG.md");
    let info = "[**@Ada**]: https://github.com/ada";
    let args = ["--select", "REL103", "--fix"];
    for old in [
        "<!-- Contributor -->\r\n\r\n",
        "<!-- Contributors -->\r\n\r\n",
        "",
    ] {
        let start = "# Changes\r\n\r\n[**@123**]: https://github.com/x/y/commit/123\r\n\r\n";
        let input = format!("{start}{old}{info}");
        let expected = format!("{start}{PEOPLE}\r\n\r\n{info}");
        fs::write(&path, input).unwrap();
        check(dir.path(), &args, 0);
        check(dir.path(), &args, 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
    let other = "[**@Zoe**]: https://github.com/Zoe";
    fs::write(&path, format!("{other}\n{info}")).unwrap();
    check(dir.path(), &args, 0);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        format!("{PEOPLE}\n\n{info}\n{other}")
    );
    for input in [
        format!("```markdown\n<!-- Contributor -->\n\n{info}\n```\n"),
        "[@hash]: https://github.com/other/project/commit/123\n".to_owned(),
    ] {
        fs::write(&path, &input).unwrap();
        check(dir.path(), &args, 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), input);
    }
}

#[test]
fn rel101_leaves_ambiguous_pr_targets_for_review_after_other_edits() {
    let dir = super::project_with_hooks();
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
        &["--select", "ALL", "--fix", "--json", "CHANGELOG.md"],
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
fn emphasize_plain_credits_and_definitions_together() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CHANGELOG.md");
    let source = "- Fix. ([@ada]) ([@Ada]) ([**@Ada**])\r\n\r\n[@Ada]: https://github.com/ADA/\r\n";
    fs::write(&path, source).unwrap();
    let args = ["--select", "REL105", "--fix"];
    let result = check_json(dir.path(), &["--select", "REL105"], 1);
    assert_eq!(result["diagnostics"].as_array().unwrap().len(), 3);
    check(dir.path(), &args, 0);
    check(dir.path(), &args, 0);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        source
            .replace("[@ada]", "[**@ada**]")
            .replace("[@Ada]", "[**@Ada**]")
    );
    fs::write(
        dir.path().join("UPGRADING.md"),
        "[**@no-profile**] and [#43]",
    )
    .unwrap();
    check(dir.path(), &args, 0);
}

#[test]
fn preserve_shared_or_ambiguous_profile_labels() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("UPGRADING.md");
    for extra in [
        "[credit][@Ada]",
        "[@ada][]",
        "![pic][@ADA]",
        "[link][ @Ada ]",
        "[**@Ada**]: https://github.com/ada",
        "[@ada]: https://github.com/Ada",
    ] {
        let source = format!("([@Ada])\n\n{extra}\n\n[@Ada]: https://github.com/ada\n");
        fs::write(&path, &source).unwrap();
        let data = check_json(dir.path(), &["--select", "REL105", "--fix"], 1);
        assert!(
            data["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .all(|d| d["replacement"].is_null())
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
    fs::write(
        &path,
        "[@hash]\n\n[@hash]: https://github.com/other/project/commit/123\n",
    )
    .unwrap();
    check(dir.path(), &["--select", "REL105"], 0);
}

#[test]
fn release_references_use_active_markdown_and_unambiguous_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("UPGRADING.md");
    let source = r#"- ([#42], [#42]) ([**@Ada]) ([@bob]) ([@unknown]) ([**@both])
- [**@Lin] and [@Kim**] have their own destinations.
- [#1](https://example.org) [#2][] [escaped][#3] ![#4] `[#5]` \[#6]
- ![Example ![nested [#9]](nested.png) [@Ada]](credit.png)
<!-- [#7] -->

```markdown
[#8] [@bob]
```

[**@lin]: https://example.org/one
[@kim**]: https://example.org/two
[**@Lin**]: https://github.com/Lin
[**@Kim**]: https://github.com/Kim
[**@ada**]: https://github.com/Ada
[**@bob**]: https://github.com/other
[@both]: https://github.com/both
[**@both**]: https://github.com/both
"#
    .replace('\n', "\r\n");
    fs::write(&path, &source).unwrap();
    let args = ["--select", "REL105", "--fix"];
    let report = check_json(dir.path(), &args, 1);
    let codes: Vec<_> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["REL105", "REL105", "REL105", "REL105"]);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        source.replace("[**@Ada]", "[**@Ada**]")
    );
}

#[test]
fn release_link_fixes_preserve_rendered_text_and_defer_migrations() {
    let dir = super::project_with_hooks();
    let root = dir.path();
    let path = root.join("UPGRADING.md");
    let header = "π [#2] by [**@zed**] and [#12] by [**@Ada**].\r\n\r\n[1.2.3]: https://github.com/acme/demo/compare/v1.2.3\r\n\r\n<!-- PR links -->\r\n\r\n";
    let p2 = "[#2]: https://github.com/munich-quantum-software/ibm-qdmi-device/pull/2";
    let p12 = "[#12]: https://github.com/munich-quantum-software/ibm-qdmi-device/pull/12";
    let section = "\r\n\r\n<!-- Contributor -->\r\n\r\n";
    let zed = "[**@zed**]: https://github.com/zed";
    let ada = "[**@Ada**]: https://github.com/Ada/";
    let original = format!("{header}{p2}\r\n{p12}{section}{zed}\r\n{ada}");
    let expected = format!("{header}{p12}\r\n{p2}\r\n\r\n{PEOPLE}\r\n\r\n{ada}\r\n{zed}");
    fs::write(&path, &original).unwrap();
    let patch = check(root, &["--select", "REL", "--diff"], 1);
    assert!(patch.contains(&format!("+{p12}")) || patch.contains(&format!("+{p2}")));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let report = check_json(root, &["--select", "ALL", "--fix"], 1);
    assert_eq!(report["changed"], serde_json::json!(["UPGRADING.md"]));
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(report["diagnostics"][0]["code"], "REL108");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    let labeled = original.replace("<!-- Contributor -->", PEOPLE);
    assert!(pulldown_cmark::Parser::new(&labeled).eq(pulldown_cmark::Parser::new(&expected)));
    assert!(check(root, &["--select", "REL102,REL103", "--diff"], 0).is_empty());
    check(
        root,
        &["--select", "ALL", "--fix", "--allow-migration", "REL108"],
        0,
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        expected.replace("/compare/", "/releases/tag/")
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
        format!(
            "{header}{p2}\n{p1}\n\n{PEOPLE}\n\n[**@ada**]: https://github.com/Ada\n[**@Zed**]: https://github.com/zed"
        )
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
