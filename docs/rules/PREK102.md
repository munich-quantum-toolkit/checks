# PREK102 · filtered-stub-hook

A `.pyi` file has the `pyi` tag, distinct from `python`. A hook can be
[configured](PREK101.md) and still skip every generated stub successfully.

## Example

```python
mqt.nox.stubs(session, modules=["mqt.demo._core"])
```

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/astral-sh/ruff-pre-commit
    rev: v0.17.8
    hooks:
      - id: ruff-format
        types_or: [python]
```

## Correction

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/astral-sh/ruff-pre-commit
    rev: v0.17.8
    hooks:
      - id: ruff-format
        types_or: [python, pyi]
```

This warning checks stages and type filters for ordinary non-executable text
stubs. Local hooks inherit `default_stages`. prek resolves filename patterns and
upstream hook defaults. Run `prek run ruff-format --files path/to/example.pyi`
with a real stub and check that the hook ran.
