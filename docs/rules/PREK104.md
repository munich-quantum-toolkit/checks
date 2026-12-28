# PREK104 · outdated-uv-lock-hook

[uv-pre-commit pins uv](https://github.com/astral-sh/uv-pre-commit/blob/0.14.0/pyproject.toml).
A checkout can pass `uv lock` locally and still fail in the hook environment
when
[the project requires a newer uv](https://docs.astral.sh/uv/reference/settings/#required-version).

## Example

```toml pyproject.toml
[tool.uv]
required-version = ">=0.13.4"
```

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/astral-sh/uv-pre-commit
    rev: 0.13.3
    hooks:
      - id: uv-lock
```

## Correction

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/astral-sh/uv-pre-commit
    rev: 0.13.4
    hooks:
      - id: uv-lock
```

A root
[`uv.toml` takes precedence](https://docs.astral.sh/uv/concepts/configuration-files/)
over `[tool.uv]`. The check compares numeric release tags with a single
`>=X.Y.Z` requirement. It skips custom entries and arguments that redirect the
project or configuration.

Verify that the minimum is a published hook tag before applying
`--fix --allow-migration PREK104`. The revision applies to every hook in the
same repository entry. Run the hooks and review any lockfile changes.
