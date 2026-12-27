# Using MQT Checks

Run commands from the project root. With no paths, `check` uses the current
directory. Explicit paths are repository-relative. Use `--` before filenames
that might start with a dash.

```sh
mqt-checks rule --all
mqt-checks rule NOX101
mqt-checks check --show-plan
mqt-checks check --select DOC102 --diff README.md
mqt-checks check --select DOC102 --fix --allow-migration DOC102 README.md
```

[NOX101](rules/NOX101.md) checks literal MQT Nox test groups by default. Passing
either `noxfile.py` or `pyproject.toml` checks both files. Python is parsed
without executing it. [DOC102](rules/DOC102.md) checks arXiv citations when
selected. [CI101](rules/CI101.md) checks that the MQT Python lint workflow can
select a root `ty` hook. Passing the hook configuration checks all workflows.
[CI102](rules/CI102.md) checks the minimum version of reusable MQT workflows.
Directory scans respect Git ignore files and skip common build, vendor and
environment directories.

## Configuration

For MQT and MQSC projects, start with `ALL` and list the exceptions. This
requires a [newer build than 0.0.1](../UPGRADING.md#unreleased). New rules then
take effect when you upgrade. For example, a project with its own Nox
conventions and archived citations could use this `pyproject.toml`
configuration.

```toml
[tool.mqt-checks]
select = ["ALL"]
ignore = ["NOX101"]
exclude = ["generated/**"]

[tool.mqt-checks.severity]
DOC102 = "warning"

[tool.mqt-checks.per-file-ignores]
"docs/archive/**" = ["DOC102"]
```

Alternatively, use `mqt-checks.toml` with the same keys at the top level.
Configure the tool in one file only. `--select ALL` enables the entire catalog
for one run. `--select` replaces the configured selection. A family such as
`DOC` enables all its members, including future additions. Use exact codes to
adopt new checks individually. `ignore` and `per-file-ignores` take precedence.
Set severity per code to `warning` or `error`. Use `--isolated` to ignore
project configuration. Use `--strict` to fail on reported analysis skips.

## Reviewing changes

`--diff` prints a unified diff without writing files. `--fix` alone never
applies a policy migration. Authorize a specific migration by code. The checker
validates the candidate edits before replacing files individually. Review the
diff in Git. MQT Checks never stages files.

## Automation

```sh
mqt-checks check --output-format json
mqt-checks rule --all --json
mqt-checks schema config
mqt-checks schema report
```

`--show-plan` lists selected rules and analysis inputs without running the
analyzers. JSON reports use schema version 1. Paths are relative to the project
root. Byte offsets start at zero and exclude the end. Lines and Unicode scalar
columns start at one. Use the byte ranges when applying edits.

Exit status 0 means no errors remain. Status 1 means that errors remain. Status
2 signals an invocation, configuration or execution problem, including
incomplete analysis in strict mode. Diagnostics go to stderr in text mode.

## Git hooks

Both prek and pre-commit can use the same hook. It requires uv on the PATH.

```yaml
repos:
  - repo: https://github.com/munich-quantum-toolkit/checks
    rev: v0.0.1
    hooks:
      - id: mqt-checks
```

Keep the hook read-only while evaluating a rule. Run a full check in CI as well,
since deleted files do not reach all file hooks. To test the hook before
release, use the [local wheel test](development.md).
