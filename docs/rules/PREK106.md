# PREK106 · ty-pass-filenames

The [Astral ty hook] runs `uv check` for the whole project. Overriding the hook
to append matched filenames causes an unexpected argument error.

## Example

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/astral-sh/ty-pre-commit
    rev: v1.5.0
    hooks:
      - id: ty
        pass_filenames: true
```

## Correction

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/astral-sh/ty-pre-commit
    rev: v1.5.0
    hooks:
      - id: ty
        pass_filenames: false
```

The migration restores the hook default. Configure the files checked by ty in
its own settings. The rule leaves local hooks, custom entries and shared YAML
values alone.

Review the change with `--diff --allow-migration PREK106`.

[Astral ty hook]: https://github.com/astral-sh/ty-pre-commit/tree/v1.5.0
