# PREK103 · ruff-hook-order

[Ruff fixes can introduce new formatting](https://docs.astral.sh/ruff/integrations/).
[prek priorities](https://prek.j178.dev/reference/configuration/#priority)
run from low to high. Equal priorities can run concurrently.

## Example

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/astral-sh/ruff-pre-commit
    rev: v0.17.8
    hooks:
      - id: ruff-check
        args: [--fix]
        priority: 7
      - id: ruff-format
        priority: 6
```

## Correction

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/astral-sh/ruff-pre-commit
    rev: v0.17.8
    hooks:
      - id: ruff-check
        args: [--fix]
        priority: 6
      - id: ruff-format
        priority: 7
```

The check looks for one pair in the same Ruff repository with explicit
priorities and fixes enabled by hook arguments or the root Ruff configuration.
Each priority in a swap gets its own edit so hook options between them stay
independent. Review which other hooks share these slots before exchanging them
with `--fix --allow-migration PREK103`. Ties and YAML anchors require a manual
edit.
