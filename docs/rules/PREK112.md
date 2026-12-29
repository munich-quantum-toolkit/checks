# PREK112 · redundant-ruff-hook-option

Let [Ruff's hook manifest] control file types and serialization. Copying
`types_or` can silently exclude a file type added in a later release. Ruff's
formatter gained Markdown by default in v0.16.5.

## Example

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/astral-sh/ruff-pre-commit
    rev: v0.17.8
    hooks:
      - id: ruff-format
        types_or: [python, pyi, jupyter, markdown]
        priority: 7
```

## Correction

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/astral-sh/ruff-pre-commit
    rev: v0.17.8
    hooks:
      - id: ruff-format
        priority: 7
```

For the verified tags v0.16.5 through v0.17.8, `--fix` removes
`require_serial: true` and matching `types_or` lists on their own lines. Custom
filters stay in place. Review comments, shared YAML and inline mappings
manually. [PREK103](PREK103.md) checks the order of the two hooks.

[Ruff's hook manifest]: https://github.com/astral-sh/ruff-pre-commit/blob/v0.17.8/.pre-commit-hooks.yaml
