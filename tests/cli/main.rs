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

use std::{fs, path::Path, process::Command};

mod bind;
mod cmake;
mod core;
mod cpp;
mod filters;
mod gates;
mod mlir;
mod qdmi;
mod review;
mod sessions;

fn check(root: &Path, args: &[&str], status: i32) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_mqt-checks"))
        .current_dir(root)
        .arg("check")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(status), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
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
fn nox101_related_spans_without_executing_or_rewriting_python() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("noxfile.py");
    let source = concat!(
        "raise RuntimeError('do not run me')\n",
        "# mqt.nox.tests(session)\n",
        "mqt.nox.tests(session, groups=['test_runner'])\n",
        "mqt.nox.tests(session, groups=dynamic)\n",
        "mqt.nox.tests(session, build_isolation=False)\n",
    );
    fs::write(&path, source).unwrap();
    fs::write(
        dir.path().join("pyproject.toml"),
        "[dependency-groups]\ntest-runner=[]\n",
    )
    .unwrap();
    let result = check(
        dir.path(),
        &["--select", "NOX101", "--json", "pyproject.toml"],
        1,
    );
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(report["skipped"].as_array().unwrap().len(), 1);
    let data = &report["diagnostics"];
    assert_eq!(data.as_array().unwrap().len(), 2);
    assert_eq!(data[0]["related"]["path"], "pyproject.toml");
    assert_eq!(data[0]["primary"]["line"], 5);
    assert!(data[0]["message"].as_str().unwrap().contains("`test`"));
    assert!(data[1]["message"].as_str().unwrap().contains("`build`"));
    check(
        dir.path(),
        &["--select", "NOX101", "--fix", "noxfile.py"],
        1,
    );
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn selection_precedes_input_reads() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("note.md"), "No citations.").unwrap();
    fs::write(dir.path().join("noxfile.py"), "mqt.nox.tests(").unwrap();
    fs::write(dir.path().join("pyproject.toml"), "bad toml").unwrap();
    check(
        dir.path(),
        &[
            "--select",
            "DOC102",
            "--isolated",
            "note.md",
            "noxfile.py",
            "missing.txt",
        ],
        0,
    );
    check(dir.path(), &["--select", "NOX101", "noxfile.py"], 2);
    check(dir.path(), &["--select", "DOCC102", "note.md"], 2);
}

#[cfg(unix)]
#[test]
fn refuses_symlink_writes() {
    let dir = tempfile::tempdir().unwrap();
    let source = "[a](https://arxiv.org/pdf/2311.03454)";
    let path = dir.path().join("target");
    fs::write(&path, source).unwrap();
    std::os::unix::fs::symlink(&path, dir.path().join("link.md")).unwrap();
    check(
        dir.path(),
        &[
            "--select",
            "DOC102",
            "--fix",
            "--allow-migration",
            "DOC102",
            "link.md",
        ],
        2,
    );
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn config_and_selection_apply_to_discovery_and_explicit_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let config = r#"
select=["DOC"]
exclude=["ignored/**"]
[severity]
DOC102="warning"
[per-file-ignores]
"skip.md"=["DOC102"]
"#;
    fs::create_dir(root.join("ignored")).unwrap();
    for file in ["note.md", "skip.md", "ignored/b.md"] {
        fs::write(root.join(file), "[a](https://arxiv.org/pdf/2311.03454)").unwrap();
    }
    fs::write(root.join("mqt-checks.toml"), config).unwrap();
    let all = check(root, &["--json"], 0);
    let explicit = check(
        root,
        &[
            "--output-format",
            "json",
            "ignored/b.md",
            "note.md",
            "skip.md",
        ],
        0,
    );
    assert_eq!(all, explicit);
    let report: serde_json::Value = serde_json::from_str(&all).unwrap();
    assert_eq!(report["inputs"], serde_json::json!(["note.md"]));
    assert_eq!(report["diagnostics"][0]["severity"], "warning");
    fs::write(
        root.join("pyproject.toml"),
        format!(
            "[tool.mqt-checks]\n{}",
            config.replace("\n[", "\n[tool.mqt-checks.")
        ),
    )
    .unwrap();
    check(root, &[], 2);
    fs::remove_file(root.join("mqt-checks.toml")).unwrap();
    let pyproject = check(root, &["--json"], 0);
    assert_eq!(all, pyproject);
}

#[test]
fn strict_skips_prevent_writes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let note = "[a](https://arxiv.org/pdf/2311.03454)";
    fs::write(root.join("note.md"), note).unwrap();
    fs::write(
        root.join("noxfile.py"),
        "mqt.nox.tests(session, groups=names)",
    )
    .unwrap();
    check(
        root,
        &[
            "--strict",
            "--select",
            "DOC,NOX",
            "--fix",
            "--allow-migration",
            "DOC102",
        ],
        2,
    );
    assert_eq!(fs::read_to_string(root.join("note.md")).unwrap(), note);
}

#[test]
fn all_selects_the_catalog_and_respects_exceptions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let all: serde_json::Value =
        serde_json::from_str(&check(root, &["--select", "ALL", "--show-plan"], 0)).unwrap();
    let codes: Vec<_> = mqt_checks::rules::RULES.iter().map(|r| r.code).collect();
    assert_eq!(all["selected"], serde_json::json!(codes));

    fs::write(
        root.join("pyproject.toml"),
        r#"
[tool.mqt-checks]
select = ["ALL"]
ignore = ["NOX", "BIND"]

[tool.mqt-checks.per-file-ignores]
"skip.md" = ["DOC102"]
"#,
    )
    .unwrap();
    fs::write(root.join("noxfile.py"), "mqt.nox.tests(").unwrap();
    for file in ["note.md", "skip.md"] {
        fs::write(root.join(file), "[a](https://arxiv.org/pdf/2311.03454)").unwrap();
    }
    let report: serde_json::Value = serde_json::from_str(&check(root, &["--json"], 1)).unwrap();
    assert_eq!(
        report["inputs"],
        serde_json::json!(["note.md", "pyproject.toml"])
    );
    assert_eq!(report["diagnostics"][0]["code"], "DOC102");
    check(root, &["--select", "NOX"], 0);
}

#[test]
fn ci101_checks_both_sides_of_the_workflow_contract() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = ".github/workflows/lint.yaml";
    let hooks = ".pre-commit-config.yaml";
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let uses = "munich-quantum-toolkit/workflows/.github/workflows/reusable-python-linter.yml@13350d1839a72acdcc87c1b12a9239faf5899b5d";
    let source = format!(
        "name: π
jobs:
  lint:
    uses: {uses}
  again: {{uses: '{uses}', with: {{enable-ty: true}}}}
  off: {{uses: {uses}, with: {{enable-ty: false}}}}
"
    )
    .replace('\n', "\r\n");
    fs::write(root.join(path), &source).unwrap();
    let missing = "ci: {skip: [ty]}\nrepos: [{repo: local, hooks: [{id: typos}]}]\n";
    fs::write(root.join(hooks), missing).unwrap();
    check(root, &[], 0);
    let from_hooks = check(root, &["--select", "CI101", "--json", hooks], 1);
    let from_job = check(root, &["--select", "CI101", "--json", path, path], 1);
    assert_eq!(from_hooks, from_job);
    let report: serde_json::Value = serde_json::from_str(&from_job).unwrap();
    let diagnostics = report["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 2);
    for (i, finding) in diagnostics.iter().enumerate() {
        let span = &finding["primary"];
        assert_eq!(span["path"], path);
        assert_eq!(span["line"], i + 4);
        let offset = source.match_indices(uses).nth(i).unwrap().0;
        assert_eq!(span["bytes"]["start"], offset);
        assert_eq!(span["bytes"]["end"], offset + uses.len());
        assert!(finding["replacement"].is_null());
    }
    fs::write(
        root.join(hooks),
        missing.replace("id: typos", "id: types, alias: ty"),
    )
    .unwrap();
    check(root, &["--select", "CI101", "--strict"], 0);
    fs::write(root.join("prek.toml"), "repos = []").unwrap();
    check(root, &["--select", "CI101", "prek.toml"], 1);
    fs::remove_file(root.join("prek.toml")).unwrap();
    fs::remove_file(root.join(hooks)).unwrap();
    check(root, &["--select", "CI101", hooks], 1);
    fs::write(
        root.join("pyproject.toml"),
        "[tool.prek]\nrepos = [{hooks = [{id = 'ty'}]}]",
    )
    .unwrap();
    check(root, &["--select", "CI", "pyproject.toml"], 0);
}

#[test]
fn ci101_distinguishes_skips_from_disabled_and_unrelated_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let path = ".github/workflows/ci.yml";
    let uses = "munich-quantum-toolkit/workflows/.github/workflows/reusable-python-linter.yml";
    let source = format!(
        r#"
jobs:
  active:
    uses: {uses}@v3.1.1
  dynamic:
    uses: {uses}@v3.1.0
    with:
      enable-ty: ${{{{ inputs.check-types }}}}
  unknown:
    uses: {uses}@unverified # v3.1.2
  bare:
    uses: {uses}@13350d1839a72acdcc87c1b12a9239faf5899b5d
    # v3.1.2
  disabled:
    uses: {uses}@v3.1.2
    with:
      enable-ty: false
  other:
    steps:
      - run: |
          echo "uses: {uses}@v3.1.2"
"#
    );
    fs::write(root.join(path), source).unwrap();
    fs::write(
        root.join(".pre-commit-config.yml"),
        "ci: {skip: [ty]}\nrepos: [{hooks: [{id: ty}]}]",
    )
    .unwrap();
    let result = check(root, &["--select", "ALL", "--strict", "--json"], 2);
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(report["skipped"].as_array().unwrap().len(), 3);
    assert_eq!(report["diagnostics"], serde_json::json!([]));
    fs::write(
        root.join("mqt-checks.toml"),
        r#"
select = ["ALL"]
[per-file-ignores]
".github/workflows/ci.yml" = ["CI101"]
"#,
    )
    .unwrap();
    fs::write(root.join(".pre-commit-config.yml"), "invalid: [").unwrap();
    check(root, &["--strict", ".pre-commit-config.yml"], 0);
}

#[test]
fn ci102_checks_reusable_workflows_independently_of_the_ty_hook() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let path = ".github/workflows/lint.yml";
    let prefix = "munich-quantum-toolkit/workflows/.github/workflows";
    let source = format!(
        "jobs:
  lint:
    uses: {prefix}/reusable-python-linter.yml@v3.0.0
  docs:
    uses: '{prefix}/reusable-docs.yml@ffe0f2765a034310f50e3e17715e744daf9789b1' # v3.0.0
  latest:
    uses: {prefix}/reusable-docs.yml@v3.10.0
  minimum:
    uses: {prefix}/reusable-docs.yml@v3.1.0
  fork:
    uses: elsewhere/workflows/.github/workflows/reusable-docs.yml@v2.0.0
  local:
    steps:
      - run: echo {prefix}/reusable-docs.yml@v3.0.0
"
    )
    .replace('\n', "\r\n");
    fs::write(root.join(path), source).unwrap();
    fs::write(root.join("prek.toml"), "repos = []").unwrap();
    let result = check(root, &["--select", "CI102", "--strict", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(report["inputs"], serde_json::json!([path]));
    let findings = report["diagnostics"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0]["primary"]["line"], 3);
    assert_eq!(findings[1]["primary"]["line"], 5);
    assert!(findings.iter().all(|d| d["replacement"].is_null()));
    check(root, &["--select", "CI102", "prek.toml"], 0);
    check(root, &["--select", "CI101", "prek.toml"], 1);
    let result = check(root, &["--select", "CI", "--json", "prek.toml", path], 1);
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 3);
}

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
    let report: serde_json::Value =
        serde_json::from_str(&check(root, &["--select", "REL101", "--json"], 1)).unwrap();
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
    let after: serde_json::Value = serde_json::from_str(&result).unwrap();
    let remaining = &after["diagnostics"][0];
    assert_eq!(remaining["code"], "REL101");
    assert!(remaining["replacement"].is_null());
    assert_eq!(
        remaining["primary"]["bytes"]["start"],
        fixed.find("663").unwrap()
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
    let output = check(root, &["--select", "ALL", "--fix", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&output).unwrap();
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
    let output = check(dir.path(), &["--select", "REL102", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&output).unwrap();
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
fn package_groups_resolve_across_includes_defaults_and_wheel_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("pyproject.toml");
    let source = r#"# π
[dependency-groups]
"Test-Base" = ["TEST.BASE"]
dev = [{ include-group = 'test__base' }]
[tool.uv]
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
    let before = check(root, &["--select", "PKG", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&before).unwrap();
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
    let report: serde_json::Value = serde_json::from_str(&after).unwrap();
    let missing = &report["diagnostics"][0];
    assert_eq!(missing["code"], "PKG101");
    assert_eq!(
        missing["primary"]["bytes"]["start"],
        expected.find("missing").unwrap()
    );
    assert_eq!(missing["related"]["line"], 2);
    assert!(missing["replacement"].is_null());
    assert!(check(root, &["--select", "PKG102", "--diff"], 0).is_empty());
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
    let result = check(dir.path(), &["--select", "PKG103,PKG105", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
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
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pyproject.toml");
    let source = r#"
[dependency-groups]
base-group = []
base_group = []
test = []
[tool.uv]
default-groups = "all"
[tool.cibuildwheel]
test-groups = ["BASE.GROUP", "T\u0045ST", """TEST"""]
overrides = [{select = "*", test-groups = ["unlisted"]}]
[tool.other]
test-groups = ["unrelated"]
"#;
    fs::write(&path, source).unwrap();
    let result = check(dir.path(), &["--select", "PKG", "--fix", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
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
    check(dir.path(), &["--select", "ALL"], 0);
}

#[test]
fn ci103_tracks_stubs_session_declarations_without_running_python() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let workflow = ".github/workflows/stubs.yaml";
    let nox = root.join("noxfile.py");
    fs::create_dir_all(root.join(".github/workflows")).unwrap();
    let uses =
        "munich-quantum-toolkit/workflows/.github/workflows/reusable-python-linter.yml@v3.1.2";
    fs::write(
        root.join(workflow),
        format!(
            "jobs:
  lint:
    uses: {uses}
    with: {{check-stubs: true}}
  off: {{uses: {uses}, with: {{check-stubs: false}}}}
  default: {{uses: {uses}}}
  other: {{uses: other/repo/.github/workflows/lint.yml@main, with: {{check-stubs: true}}}}
"
        ),
    )
    .unwrap();
    let result = check(root, &["--select", "CI103", "--json", "noxfile.py"], 1);
    let report: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(report["diagnostics"][0]["primary"]["line"], 3);
    for (source, status) in [
        ("import nox\n@nox.session\ndef stubs(s): pass", 0),
        (
            "import nox\n@nox.session(default=False, python=['3.13','3.14'])\ndef stubs(s): pass",
            0,
        ),
        ("from nox import *\n@session()\ndef stubs(s): pass", 2),
        (
            "import nox as nx\n@nx.session(name='stubs')\ndef generate(s): pass",
            0,
        ),
        (
            "from nox import session as task\n@task()\ndef stubs(s): pass",
            0,
        ),
        (
            "from nox import session\n@session(name='other')\ndef stubs(s): pass",
            1,
        ),
        ("# @nox.session\ndef stubs(s): pass", 1),
        ("@other.session\ndef stubs(s): pass", 1),
        (
            "import nox\n@nox.session(name=name)\ndef generate(s): pass",
            2,
        ),
        ("import nox\n@nox.session(**kw)\ndef generate(s): pass", 2),
        (
            "import nox\nif enabled:\n @nox.session\n def stubs(s): pass",
            2,
        ),
        ("import nox\nnox.session(name='stubs')(generate)", 2),
    ] {
        fs::write(
            &nox,
            format!("raise RuntimeError('never execute')\n{source}\n"),
        )
        .unwrap();
        let by_nox = check(
            root,
            &["--select", "CI103", "--json", "--strict", "./noxfile.py"],
            status,
        );
        let by_job = check(
            root,
            &["--select", "CI103", "--json", "--strict", workflow],
            status,
        );
        assert_eq!(by_nox, by_job);
    }
    fs::write(nox, "bad(").unwrap();
    let dynamic = "${{ inputs.generate }}";
    fs::write(
        root.join(workflow),
        format!("jobs:\n  lint:\n    uses: {uses}\n    with:\n      check-stubs: {dynamic}\n"),
    )
    .unwrap();
    let result = check(root, &["--select", "CI103", "--strict", "--json"], 2);
    assert!(result.contains("dynamic check-stubs"));
    check(root, &["--select", "CI102", "--strict"], 0);
}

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
fn nox102_checks_script_metadata_and_top_level_imports_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let nox = root.join("noxfile.py");
    fs::write(root.join("pyproject.toml"), "invalid = [").unwrap();
    let args = [
        "--isolated",
        "--select",
        "NOX102",
        "--strict",
        "--json",
        "noxfile.py",
    ];
    let script = "# /// script\r\n# dependencies = ['mqt-nox-extra'] # mqt-nox\r\n# ///\r\n";
    for import in [
        "import os, mqt.nox as nx",
        "from mqt . nox . utils import helper",
        "from mqt import (nox as nx,)",
    ] {
        let source = format!("{script}{import}\nimport mqt.nox\n");
        fs::write(&nox, &source).unwrap();
        let result = check(root, &args, 1);
        let report: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(report["inputs"], serde_json::json!(["noxfile.py"]));
        let findings = report["diagnostics"].as_array().unwrap();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["primary"]["line"], 4);
        assert_eq!(findings[0]["related"]["line"], 1);
        fs::write(&nox, source.replace("mqt-nox-extra", "MqT._Nox[test]~=1.1")).unwrap();
        check(root, &args, 0);
    }
    for source in [
        "import mqt.nox".to_owned(),
        format!("{script}if TYPE_CHECKING:\n    import mqt.nox"),
        format!("{script}import mqt.noxious\nfrom other import nox"),
        format!("'''\n{script}'''\nimport mqt.nox"),
        "# /// script\n# dependencies = []\nimport mqt.nox".to_owned(),
    ] {
        fs::write(&nox, source).unwrap();
        check(root, &args, 0);
    }
    fs::write(&nox, format!("{script}\n{script}import mqt.nox")).unwrap();
    check(root, &args, 2);
    check(
        root,
        &["--isolated", "--select", "NOX102", "pyproject.toml"],
        0,
    );
}

#[test]
fn nox101_tracks_helper_defaults_and_explicit_groups() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = concat!(
        "mqt.nox.docs(s, build_isolation=False)\n",
        "mqt.nox.minimums(s)\n",
        "mqt.nox.qiskit(s)\n",
        "mqt.nox.stubs(s, modules=['mqt.example'])\n",
        "mqt.nox.utils.install(s, groups=('test-runner',))\n",
        "mqt.nox.utils.install(s)\n",
        "other.docs(s, **kwargs)\n",
    );
    fs::write(root.join("noxfile.py"), source).unwrap();
    let output = check(root, &["--strict", "--json"], 1);
    let report: serde_json::Value = serde_json::from_str(&output).unwrap();
    let findings = report["diagnostics"].as_array().unwrap();
    assert_eq!(findings.len(), 6);
    for (finding, (text, group)) in findings.iter().zip([
        ("mqt.nox.docs", "docs"),
        ("False", "build"),
        ("mqt.nox.minimums", "test"),
        ("mqt.nox.qiskit", "test"),
        ("mqt.nox.stubs", "build"),
        ("test-runner", "test-runner"),
    ]) {
        let bytes = &finding["primary"]["bytes"];
        let range: std::ops::Range<usize> = serde_json::from_value(bytes.clone()).unwrap();
        assert_eq!(&source[range], text);
        assert!(
            finding["message"]
                .as_str()
                .unwrap()
                .ends_with(&format!("`{group}`"))
        );
    }
    fs::write(
        root.join("pyproject.toml"),
        "[dependency-groups]\nbuild=[]\ntest=[]\ndocs=[]\ntest_runner=[]\n",
    )
    .unwrap();
    check(root, &["--strict", "pyproject.toml"], 0);
}

#[test]
fn nox103_fixes_only_unambiguous_group_literals() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("noxfile.py");
    let source = concat!(
        "# π test_base\r\n",
        "mqt.nox.tests(s, groups=['test_base','unknown'], build_isolation=False)\r\n",
        "mqt.nox.utils.install(s, groups=(\"TEST...base\", 'AMBIGUOUS', '-INVALID'))\r\n",
        "mqt.nox.docs(s)\r\n",
    );
    fs::write(&path, source).unwrap();
    fs::write(
        root.join("pyproject.toml"),
        "[dependency-groups]\nTest-Base=[]\nBUILD=[]\nDocs=[]\nambiguous=[]\nAmbiguous=[]\n-invalid=[]\n",
    )
    .unwrap();
    let preview = check(root, &["--select", "NOX103", "--diff", "pyproject.toml"], 1);
    assert!(preview.contains("Test-Base"));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    let output = check(
        root,
        &["--select", "ALL", "--fix", "--json", "noxfile.py"],
        1,
    );
    let report: serde_json::Value = serde_json::from_str(&output).unwrap();
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(report["diagnostics"][0]["code"], "NOX101");
    let expected = source
        .replace("'test_base'", "'Test-Base'")
        .replace("TEST...base", "Test-Base");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    check(root, &["--select", "NOX103", "--fix"], 0);
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}
