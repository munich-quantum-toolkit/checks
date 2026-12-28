# PREK101 · missing-stub-hook

[MQT Nox] passes generated stubs to `license-tools`, `ruff-check` and
`ruff-format`. A missing hook can go unnoticed because the first formatting
passes allow status 1. A final `ruff-check` run requires success.

## Example

```python
mqt.nox.stubs(session, modules=["mqt.demo._core"])
```

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/emzeat/mz-lictools
    rev: v2.10.0
    hooks:
      - id: license-tools
  - repo: https://github.com/astral-sh/ruff-pre-commit
    rev: v0.17.8
    hooks:
      - id: ruff-check
```

## Correction

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/emzeat/mz-lictools
    rev: v2.10.0
    hooks:
      - id: license-tools
  - repo: https://github.com/astral-sh/ruff-pre-commit
    rev: v0.17.8
    hooks:
      - id: ruff-check
      - id: ruff-format
```

This warning checks the first direct `mqt.nox.stubs` call against the root
[prek configuration](CI101.md). IDs and explicit aliases both count. Review
custom hooks before giving them a shared alias.

[MQT Nox]: https://github.com/munich-quantum-toolkit/nox/blob/v1.1.0/src/mqt/nox/utils.py
