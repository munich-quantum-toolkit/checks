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

From your project root, use [uv](https://docs.astral.sh/uv/) to see which rules
apply and preview proposed edits.

```sh
uvx mqt-checks@0.0.2 check --select ALL --statistics
uvx mqt-checks@0.0.2 check --select ALL --diff
```

For regular use, install the command or download a
[native executable](https://github.com/munich-quantum-toolkit/checks/releases).

```sh
uv tool install mqt-checks==0.0.2
mqt-checks rule
```

Browse the
[rule families](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/usage.md#rule-families)
for worked examples and corrections. Explore a family or read one explanation
from your installed version.

```sh
mqt-checks rule NOX
mqt-checks rule NOX101
```

All rules run as errors by default. Keep exceptions in `pyproject.toml`. For
example, to allow archived documentation to retain direct PDF links, use

```toml
[tool.mqt-checks.per-file-ignores]
"docs/archive/**" = ["DOC102"]
```

With 0.0.2, set `select = ["ALL"]` under `[tool.mqt-checks]` to enable the full
catalog.

The
[usage guide](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/usage.md)
covers project configuration, Git hooks, JSON reports and automatic fixes.

See the
[contributor guide](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/development.md)
to add a rule, run its examples and compare changes across MQT repositories.

## Contributors

[MQSC](https://mq.sc) develops and maintains MQT Checks with help from
[community contributors](https://github.com/munich-quantum-toolkit/checks/graphs/contributors).
Our
[policy for coding agents](https://github.com/munich-quantum-toolkit/checks/blob/main/docs/ai_usage.md)
explains which changes an agent can merge and who approves releases.

## License

MQT Checks is licensed under the
[Apache License 2.0](https://github.com/munich-quantum-toolkit/checks/blob/main/LICENSE).
