# Upgrade Guide

This document describes breaking changes and how to upgrade. For a complete list
of changes, see the [changelog].

## [Unreleased]

With `PKG102` enabled, `--fix` now aligns literal `uv pip install --group`
arguments in cibuildwheel setup commands with `[dependency-groups]` spelling.
Preview changes with `--diff` or ignore `PKG102` to opt out. ([#69])
([**@burgholzer**])

With `ALL` or `DOC`, `--fix` quotes extras in simple Markdown installation
commands. Ignore `DOC103` to opt out. Editing `pyproject.toml` also rechecks
documented extras in the README and Markdown guides. ([#61]) ([**@burgholzer**])

With `ALL` or `REL`, `--fix` corrects `/pulls/NUMBER` in GitHub PR definitions
whose numbers match the labels. Ignore `REL106` to opt out. ([#46])
([**@burgholzer**])

With `ALL` or `REL`, `--fix` can repair the emphasis of an unresolved
contributor reference in `CHANGELOG.md` or `UPGRADING.md`. The login stays
unchanged. Ignore `REL105` to opt out. ([#45]) ([**@burgholzer**])

With `ALL` or `CORE`, `--fix` updates the `MQT_CORE_MLIR_VERSION` default in
`docs/installation.md` when `cmake/SetupMLIR.cmake` changes. Ignore `CORE105` if
the guide targets a different revision. ([#42]) ([**@burgholzer**])

With `ALL` or `CI`, `--fix` corrects the case of unambiguous built-in names in
`extend-default-filters`. Ignore `CI106` to opt out. Workflows containing YAML
anchors require manual edits for `CI106` and the `CI104` migration. ([#29])
([**@burgholzer**])

`BIND` checks `noxfile.py` even if you ignore `NOX`. With `ALL` or `BIND`,
`--fix` wraps a literal module name in a list when calling `mqt.nox.stubs`.
Ignore `BIND102` to opt out. The separate `BIND101` build dependency change
requires explicit migration and a refreshed lockfile. ([#19])
([**@burgholzer**])

With `ALL` or `CPP`, `--fix` now corrects spacing in clang-tidy suppressions and
changes leading suppression comments from `///` to `//`. Run clang-tidy again to
review warnings that a spaced list previously hid. Ignore `CPP102` or `CPP103`
to opt out of either change. ([#16]) ([**@burgholzer**])

With `ALL` or `NOX`, `--fix` now aligns explicit group names in `noxfile.py`
with their declarations. Ignore `NOX103` to allow alternative spellings. ([#14])
([**@burgholzer**])

The default `NOX101` check now covers more MQT Nox 1.1 helpers. If a new
diagnostic appears, check the
[groups required by that helper](docs/rules/NOX101.md) before changing
`pyproject.toml`. ([#14]) ([**@burgholzer**])

With `ALL` or `PKG`, `--fix` now aligns literal dependency group references in
`pyproject.toml` with their declarations. Ignore `PKG102` to allow alternative
spellings. ([#10]) ([**@burgholzer**])

With `ALL` or `REL` selected, `--fix` now sorts PR and contributor reference
definitions in `CHANGELOG.md` and `UPGRADING.md`. To keep your existing order,
ignore `REL102` and `REL103`. The arXiv migration still requires explicit
approval. ([#9]) ([**@burgholzer**])

Upgrade the executable and the hook together before enabling `ALL`, `CI101` or
`CI102`. Version 0.0.1 rejects these selectors. The default selection remains
`NOX101`. To pick up new rules on each upgrade, set `select = ["ALL"]` and list
exceptions in `ignore` or `per-file-ignores`. Upgrade MQT Workflows to v3.1.0 or
later. `CI101` assumes type checking is enabled unless explicitly disabled.
([#7]) ([**@burgholzer**])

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

[Unreleased]: https://github.com/munich-quantum-toolkit/checks/compare/v0.0.1...HEAD
[0.0.1]: https://github.com/munich-quantum-toolkit/checks/releases/tag/v0.0.1

<!-- PR links (sorted by PR number in descending order) -->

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

<!-- Contributor -->

[**@burgholzer**]: https://github.com/burgholzer

<!-- General links -->

[changelog]: CHANGELOG.md
[Git hook]: docs/usage.md#git-hooks
[arXiv link migration]: docs/rules/DOC102.md
