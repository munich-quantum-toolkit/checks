# PREK105 · unknown-ty-selector

The [Astral ty hook] forwards its arguments to `uv check`. A group name passed
to `--extra` makes environment setup fail before ty starts.

## Example

```toml
[project]
name = "mqt-example"

[dependency-groups]
typing = ["pytest"]
```

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/astral-sh/ty-pre-commit
    rev: v1.5.0
    hooks:
      - id: ty
        args: [--isolated, --extra=typing]
```

## Correction

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/astral-sh/ty-pre-commit
    rev: v1.5.0
    hooks:
      - id: ty
        args: [--isolated, --group=typing]
```

The migration uses the exact spelling from the declaration for equivalent names
such as `Test_Base` and `test-base`. Dynamic extras leave group checks active.
The migration swaps `--group` and `--extra` only when the name exists in the
other table and the other options permit the change. Review the resulting
environment. Exclusions and `--only-group` need manual review. In particular,
`--no-dev` takes precedence over `--group dev`. [NOX107](NOX107.md) applies the
same checks to MQT Nox install arguments.

Review the change with `--select PREK105 --diff`.

[Astral ty hook]: https://github.com/astral-sh/ty-pre-commit/tree/v1.5.0
