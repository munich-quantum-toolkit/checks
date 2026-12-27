[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg?style=flat-square)](LICENSE)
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

Until the first release, install from source with
[uv](https://docs.astral.sh/uv/), stable Rust and a C compiler.

```sh
uv tool install git+https://github.com/munich-quantum-toolkit/checks
```

Run the following commands at the root of a project.

```sh
mqt-checks check
mqt-checks rule --all
mqt-checks check --select DOC102 --diff README.md
```

The [usage guide](docs/usage.md) covers configuration, Git hooks, JSON reports
and automatic fixes. Start with the two rule pages to see what the tool checks.

- [NOX101 · Missing dependency group](docs/rules/NOX101.md)
- [DOC102 · arXiv abstract links](docs/rules/DOC102.md)

See the [contributor guide](docs/development.md) to add a rule, run its examples
and compare changes across MQT repositories.

## Contributors

This project is created and maintained by [MQSC](https://mq.sc), with
contributions from the community.

<p align="center">
  <a href="https://github.com/munich-quantum-toolkit/checks/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=munich-quantum-toolkit/checks" alt="Contributors to munich-quantum-toolkit/checks" />
  </a>
</p>

## License

MQT Checks is licensed under the [Apache License 2.0](LICENSE).
