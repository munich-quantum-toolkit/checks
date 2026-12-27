[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg?style=flat-square)](https://github.com/munich-quantum-toolkit/checks/blob/main/LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/munich-quantum-toolkit/checks/ci.yml?branch=main&style=flat-square&logo=github&label=ci)](https://github.com/munich-quantum-toolkit/checks/actions/workflows/ci.yml)

<p align="center">
  <a href="https://mqt.readthedocs.io">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/munich-quantum-toolkit/.github/refs/heads/main/docs/_static/logo-mqt-dark.svg" width="60%">
      <img src="https://raw.githubusercontent.com/munich-quantum-toolkit/.github/refs/heads/main/docs/_static/logo-mqt-light.svg" width="60%" alt="MQT Logo">
    </picture>
  </a>
</p>

# MQT Checks

MQT Checks is a fast, Rust-based linter for repositories in the
[Munich Quantum Toolkit (MQT)](https://mqt.readthedocs.io).
It checks conventions that span multiple files, points to both sides of a
mismatch and previews fixes before changing a project.

For example, if a Nox session requests a missing dependency group, MQT Checks
shows the call alongside the project's group declarations.

```text
error[NOX101]: Nox requests undeclared dependency group `test-runer`
    ╭▸ noxfile.py:119:18
    │
119 │         groups=["test-runer"],
    │                  ━━━━━━━━━━
    │
    ⸬  pyproject.toml:160:2
    │
160 │ [dependency-groups]
    │  ───────────────── related declaration
    │
    ╰ help: Correct the request or declare the group in pyproject.toml
```

## Getting Started

Run a check with [uv](https://docs.astral.sh/uv/) from your project root.

```sh
uvx mqt-checks@0.0.1 check
```

For regular use, install the command or download a
[native executable](https://github.com/munich-quantum-toolkit/checks/releases).

```sh
uv tool install mqt-checks==0.0.1
mqt-checks rule --all
mqt-checks check --select DOC102 --diff README.md
```

The
[usage guide](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/usage.md)
covers configuration, Git hooks, JSON reports and automatic fixes. Each rule
page includes a failing example and a correction.

- [BIND101 · Missing stub generator](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/BIND101.md)
- [BIND102 · Stub module list](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/BIND102.md)
- [CI101 · Missing ty hook](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/CI101.md)
- [CI102 · Outdated MQT Workflows](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/CI102.md)
- [CI103 · Missing stubs session](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/CI103.md)
- [CMAKE101 · Fetch below the minimum](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/CMAKE101.md)
- [CMAKE102 · Stale fetch version](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/CMAKE102.md)
- [CORE101 · Incompatible Core requirements](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/CORE101.md)
- [CORE102 · Stale Core library exclusion](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/CORE102.md)
- [CPP101 · Unscoped clang-tidy suppression](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/CPP101.md)
- [CPP102 · Whitespace before a clang-tidy check list](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/CPP102.md)
- [CPP103 · Suppression in a documentation comment](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/CPP103.md)
- [MLIR101 · Redundant verification after MLIR parsing](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/MLIR101.md)
- [NOX101 · Missing dependency group](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/NOX101.md)
- [NOX102 · Missing mqt-nox dependency](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/NOX102.md)
- [NOX103 · Nox group spelling](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/NOX103.md)
- [PKG101 · Unknown package group](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/PKG101.md)
- [PKG102 · Group reference spelling](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/PKG102.md)
- [DOC101 · reStructuredText review waiver](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/DOC101.md)
- [DOC102 · arXiv abstract links](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/DOC102.md)
- [REL101 · Mismatched PR links](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/REL101.md)
- [REL102 · PR link order](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/REL102.md)
- [REL103 · Contributor link order](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/REL103.md)
- [REV101 · Missing Renovate configuration](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/REV101.md)
- [REV102 · Missing typos hook](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/REV102.md)

See the
[contributor guide](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/development.md)
to add a rule, run its examples and compare changes across MQT repositories.

## Contributors

This project is created and maintained by [MQSC](https://mq.sc), with
contributions from the community.

<p align="center">
  <a href="https://github.com/munich-quantum-toolkit/checks/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=munich-quantum-toolkit/checks" alt="Contributors to munich-quantum-toolkit/checks" />
  </a>
</p>

## License

MQT Checks is licensed under the
[Apache License 2.0](https://github.com/munich-quantum-toolkit/checks/blob/main/LICENSE).
