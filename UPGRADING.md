# Upgrade Guide

This document describes breaking changes and how to upgrade. For a complete list
of changes, see the [changelog].

## [Unreleased]

Review one migration at a time. Run `mqt-checks check --select PREK109 --diff`
to preview the new prek minimum. Apply it with
`mqt-checks check --select PREK109 --fix --allow-migration PREK109`. A plain
`--diff` previews every available edit for the selected rules. ([#165])
([**@burgholzer**])

### Update selections and tool versions

Remove `CI115`, `CPP101`, `DOC102` and `DOC107` from `--allow-migration`
arguments. These rules now apply their proposed edits with `--fix` alone. Remove
the flag if the list becomes empty. ([#122]) ([**@burgholzer**])

Upgrade uv to 0.13.17 or later before running
`--fix --allow-migration PKG110,PKG108`. Check the lockfile with
`uv lock --check` and run the hooks. Remove `PREK104` from selections and
overrides. ([#133]) ([**@burgholzer**])

Remove `NOX105` from selections and overrides. Run
`--fix --allow-migration NOX102,NOX104` to update `mqt-nox` requirements, then
refresh `uv.lock` and run the affected Nox sessions. ([#134])
([**@burgholzer**])

Review `--select PKG111 --diff` for updates to testing, documentation and
development tools. After applying them, run `uv lock` and exercise the affected
sessions. ([#136]) ([**@burgholzer**])

Direct pytest runs also need to meet the `PKG111` minimum. Update older
environments with `uv sync --group test` if the project defines a `test` group.
([#164]) ([**@burgholzer**])

For globally installed hooks, run `uv tool install --upgrade prek` before
applying `--fix --allow-migration PREK109`. This sets the minimum supported
runner in the hook configuration. ([#143]) ([**@burgholzer**])

### Review hooks and repository settings

After applying `--fix --allow-migration PREK110`, run
`uvx prek run check-merge-conflict --all-files`. If CI uses pre-commit, run the
same check there too. Its Python implementation can flag reStructuredText
headings with exactly seven equals signs. ([#144]) ([**@burgholzer**])

`PREK111` changes what goes into a commit when using installed prek hooks.
Review the two whitespace hooks before opting in with
`--fix --allow-migration PREK111`. Other hooks still require manual staging.
([#145]) ([**@burgholzer**])

`REV101` now checks repositories with a root hook configuration,
`pyproject.toml`, `README.md`, `CMakeLists.txt` or `package.json`. Enable
Renovate before using `--fix --allow-migration REV101` to record the repo-review
waiver. ([#129]) ([**@burgholzer**])

### Check documentation and releases

Use `DOC108` to find `.rst` pages, including in repositories without Python
metadata. `DOC101` now checks Markdown projects with repo-review configuration
for the missing `PC170` waiver. Review other sources before applying
`--fix --allow-migration DOC101`. ([#128]) ([**@burgholzer**])

Remove `REL104` and `REL107` from rule selections and overrides. Run the `rumdl`
check hook with `MD052.shortcut-syntax = true`. `PREK107` checks this setup and
can update an existing configuration. For version numbers, rumdl can skip dotted
shortcuts like `[0.0.1]`. Use `[0.0.1][]` or verify release links in a project
test. ([#130]) ([**@burgholzer**])

Use `--select REL105 --fix` to put author names in bold in both release files.
`REL105` now enforces `[**@login**]`. Check missing or shared definitions
manually. ([#132])
([**@burgholzer**])

Review the links added to `[project.urls]` by
`--fix --allow-migration PKG115,PKG116` before publishing. Check the manual
version and the changelog's branch. ([#152]) ([**@burgholzer**])

### Review Python diagnostics and coverage

After `--fix --allow-migration LINT103`, review `ruff format --diff` and rerun
doctests if the example code changes. ([#149]) ([**@burgholzer**])

If you pass `--config preview=false` to Ruff, review the formatting diff before
applying `LINT104`. The global override will now reach the formatter even where
a matching local setting used to take precedence. ([#157]) ([**@burgholzer**])

After applying `LINT105`, run `ruff check --no-fix` and review import sorting
and unused suppressions. Ruff now recognizes first-party modules inside the
namespace. ([#161]) ([**@burgholzer**])

Review your coverage report after `--fix --allow-migration PKG113`. The built-in
Coverage.py exclusions keep stubs and type-checking guards out of the report.
Functions with `tuple[int, ...]` annotations count again. ([#146])
([**@burgholzer**])

If you select `NOX106` explicitly, include `BIND106` to check stub output flags.
Use `--select NOX106,BIND106 --diff` to preview both migrations. ([#176])
([**@burgholzer**])

### Build and test native packages

Check `tool.uv.cache-keys` in `pyproject.toml` after opting in to `PKG114`. Run
`uv sync` and verify that changing a native build input refreshes the installed
library. Keep project-specific inputs in the list. ([#147]) ([**@burgholzer**])

Use `--fix --allow-migration PKG117` to update simple scikit-build-core paths.
Adjust scripts that refer to the old build directory. Rebuild once per wheel tag
and build type. ([#153]) ([**@burgholzer**])

Rerun the wheel tests after applying `PKG119`. With `test-groups`, cibuildwheel
installs the wheel before the test dependencies. Review platform overrides and
custom installer flags together. ([#160]) ([**@burgholzer**])

Use `--fix --allow-migration CI117` to fail a build at the upload step when a
required artifact is missing. Review intentionally optional uploads first.
([#151]) ([**@burgholzer**])

Rebuild tests after `--fix --allow-migration CPP109`. GoogleTest comparison
macros bind operands to const references, which can affect overload selection
and require definitions for static constants. ([#150]) ([**@burgholzer**])

Review test jobs that use filters before adopting `CMAKE106`. After the
migration, a filter that matches no tests fails the job. ([#162])
([**@burgholzer**])

`CMAKE107` removes `repeat` settings that retry failed tests until they pass.
Investigate intermittent failures that become visible after this change.
([#163]) ([**@burgholzer**])

## [0.0.3]

Upgrade to `mqt-checks==0.0.3` and pin the [Git hook] to `v0.0.3`. Start with a
read-only inventory and preview the proposed edits.

```sh
uvx mqt-checks@0.0.3 check --statistics
uvx mqt-checks@0.0.3 check --diff
```

### All rules run as errors by default

An unconfigured check now runs all 98 rules. An existing `select` still limits
the selection. To keep the 0.0.2 selection during rollout, set
`select = ["NOX101"]` under `[tool.mqt-checks]`. Previously advisory findings
can now fail CI. Use the [severity table](docs/usage.md#configuration) to keep
individual rules visible as warnings. ([#111]) ([**@burgholzer**])

Review the [12 safe fixes](#safe-fixes) before running `--fix` on an
unconfigured project. They can now edit files across all rule families. The 46
opt-in migrations still require `--allow-migration` for each rule. ([#111])
([**@burgholzer**])

### Review project defaults

- Update MQT Workflows references to v3.1.2 or newer.
  [CI102](docs/rules/CI102.md) now checks both jobs and steps. Use
  [CI115](docs/rules/CI115.md) to let callers inherit future C++ workflow
  defaults. ([#118]) ([#116]) ([**@burgholzer**])
- Python projects need explicit defaults for [Ruff](docs/rules/LINT101.md) and
  [ty](docs/rules/LINT102.md). Preview the `LINT101` migration before approving
  it. It can replace a selector list and its comments with `ALL`. ([#113])
  ([**@burgholzer**])
- Rerun coverage after applying [PKG109](docs/rules/PKG109.md). A previously
  ignored coverage threshold can now fail CI. ([#117]) ([**@burgholzer**])

## [0.0.2]

Upgrade to `mqt-checks==0.0.2` and pin the [Git hook] to `v0.0.2`. Version 0.0.1
rejects `ALL` and new rule codes such as `CI101` and `CI102`. The unconfigured
default remains `NOX101`. It now checks more MQT Nox 1.1 helpers. Review the
[required groups](docs/rules/NOX101.md) if it flags a new call. ([#14])
([**@burgholzer**])

### Adopt the full rule set

Start with a read-only inventory and preview the proposed edits.

```sh
uvx mqt-checks@0.0.2 check --select ALL --statistics
uvx mqt-checks@0.0.2 check --select ALL --diff
```

For MQT and MQSC projects, set `select = ["ALL"]` and record exceptions in
`ignore` or `per-file-ignores` in the
[configuration](docs/usage.md#configuration). New rules then take effect on each
upgrade. MQT Workflows callers should use v3.1.0 or later. `CI101` assumes type
checking is enabled unless explicitly disabled. ([#7]) ([**@burgholzer**])

### Opt-in migrations

Preview both safe fixes and opt-in migrations with `--diff`. Each of the 39
migrations requires explicit approval. Use `--allow-migration` only with
`--fix`. For example, to migrate [arXiv links](docs/rules/DOC102.md), select the
rule and approve it in the same command. ([#93]) ([**@burgholzer**])

```sh
uvx mqt-checks@0.0.2 check --select DOC102 --fix --allow-migration DOC102
```

### Safe fixes

With `--fix`, these 12 rules can edit files as soon as you select them. Add a
code to `ignore` to disable that rule, including its diagnostic.

- `PKG102` and `NOX103` align group references with their declared spelling,
  including literal `uv pip install --group` arguments in cibuildwheel commands.
  ([#69]) ([#14]) ([#10]) ([**@burgholzer**])
- `DOC103` quotes extras in Markdown installation commands. A change to
  `pyproject.toml` can trigger checks in the README and Markdown guides. ([#61])
  ([**@burgholzer**])
- `REL106` fixes GitHub pull request paths with matching numbers. `REL105`
  repairs unresolved author emphasis without changing the login. `REL102` and
  `REL103` sort PR and author definitions. ([#46]) ([#45]) ([#9])
  ([**@burgholzer**])
- `CORE105` updates the documented `MQT_CORE_MLIR_VERSION` default. Ignore it if
  the installation guide targets a different revision. ([#42])
  ([**@burgholzer**])
- `CI106` fixes the case of built-in names in `extend-default-filters`.
  Workflows with YAML anchors require manual edits for `CI106` and the `CI104`
  migration. ([#29]) ([**@burgholzer**])
- `BIND102` wraps a literal module name in a list for `mqt.nox.stubs`. `BIND`
  reads `noxfile.py` even if you ignore `NOX`. Run `uv lock` after opting into
  the separate `BIND101` dependency migration. ([#19]) ([**@burgholzer**])
- `CPP102` and `CPP103` correct spacing and leading comment markers in
  clang-tidy suppressions. Rerun clang-tidy to review any warnings that a spaced
  list previously hid. ([#16]) ([**@burgholzer**])

## [0.0.1]

### Adopting MQT Checks

The first release checks MQT Nox dependency groups by default. If you have been
running from a Git checkout, pin the CLI and the [Git hook] to the same patch
release. Select individual rule codes to keep future checks opt-in. ([#5])
([**@burgholzer**])

```sh
uvx mqt-checks@0.0.1 check --select NOX101
```

Preview the optional [arXiv link migration] with `--diff` before applying it.

```sh
uvx mqt-checks@0.0.1 check --select DOC102 --diff
```

<!-- Version links -->

[Unreleased]: https://github.com/munich-quantum-toolkit/checks/compare/v0.0.3...HEAD
[0.0.3]: https://github.com/munich-quantum-toolkit/checks/compare/v0.0.2...v0.0.3
[0.0.2]: https://github.com/munich-quantum-toolkit/checks/compare/v0.0.1...v0.0.2
[0.0.1]: https://github.com/munich-quantum-toolkit/checks/releases/tag/v0.0.1

<!-- PR links (sorted by PR number in descending order) -->

[#176]: https://github.com/munich-quantum-toolkit/checks/pull/176
[#165]: https://github.com/munich-quantum-toolkit/checks/pull/165
[#164]: https://github.com/munich-quantum-toolkit/checks/pull/164
[#163]: https://github.com/munich-quantum-toolkit/checks/pull/163
[#162]: https://github.com/munich-quantum-toolkit/checks/pull/162
[#161]: https://github.com/munich-quantum-toolkit/checks/pull/161
[#160]: https://github.com/munich-quantum-toolkit/checks/pull/160
[#157]: https://github.com/munich-quantum-toolkit/checks/pull/157
[#153]: https://github.com/munich-quantum-toolkit/checks/pull/153
[#152]: https://github.com/munich-quantum-toolkit/checks/pull/152
[#151]: https://github.com/munich-quantum-toolkit/checks/pull/151
[#150]: https://github.com/munich-quantum-toolkit/checks/pull/150
[#149]: https://github.com/munich-quantum-toolkit/checks/pull/149
[#147]: https://github.com/munich-quantum-toolkit/checks/pull/147
[#146]: https://github.com/munich-quantum-toolkit/checks/pull/146
[#145]: https://github.com/munich-quantum-toolkit/checks/pull/145
[#144]: https://github.com/munich-quantum-toolkit/checks/pull/144
[#143]: https://github.com/munich-quantum-toolkit/checks/pull/143
[#136]: https://github.com/munich-quantum-toolkit/checks/pull/136
[#134]: https://github.com/munich-quantum-toolkit/checks/pull/134
[#133]: https://github.com/munich-quantum-toolkit/checks/pull/133
[#132]: https://github.com/munich-quantum-toolkit/checks/pull/132
[#130]: https://github.com/munich-quantum-toolkit/checks/pull/130
[#129]: https://github.com/munich-quantum-toolkit/checks/pull/129
[#128]: https://github.com/munich-quantum-toolkit/checks/pull/128
[#122]: https://github.com/munich-quantum-toolkit/checks/pull/122
[#118]: https://github.com/munich-quantum-toolkit/checks/pull/118
[#117]: https://github.com/munich-quantum-toolkit/checks/pull/117
[#116]: https://github.com/munich-quantum-toolkit/checks/pull/116
[#113]: https://github.com/munich-quantum-toolkit/checks/pull/113
[#111]: https://github.com/munich-quantum-toolkit/checks/pull/111
[#93]: https://github.com/munich-quantum-toolkit/checks/pull/93
[#69]: https://github.com/munich-quantum-toolkit/checks/pull/69
[#61]: https://github.com/munich-quantum-toolkit/checks/pull/61
[#46]: https://github.com/munich-quantum-toolkit/checks/pull/46
[#45]: https://github.com/munich-quantum-toolkit/checks/pull/45
[#42]: https://github.com/munich-quantum-toolkit/checks/pull/42
[#29]: https://github.com/munich-quantum-toolkit/checks/pull/29
[#19]: https://github.com/munich-quantum-toolkit/checks/pull/19
[#16]: https://github.com/munich-quantum-toolkit/checks/pull/16
[#14]: https://github.com/munich-quantum-toolkit/checks/pull/14
[#10]: https://github.com/munich-quantum-toolkit/checks/pull/10
[#9]: https://github.com/munich-quantum-toolkit/checks/pull/9
[#7]: https://github.com/munich-quantum-toolkit/checks/pull/7
[#5]: https://github.com/munich-quantum-toolkit/checks/pull/5

<!-- Contributor links (sorted alphabetically) -->

[**@burgholzer**]: https://github.com/burgholzer

<!-- General links -->

[changelog]: CHANGELOG.md
[Git hook]: docs/usage.md#git-hooks
[arXiv link migration]: docs/rules/DOC102.md
