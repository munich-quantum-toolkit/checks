# PREK111 · stage-whitespace-fixes

The standard `end-of-file-fixer` and `trailing-whitespace` hooks perform
mechanical edits. With [`stage_fixed`] the installed prek hook can include these
edits in the current commit without requiring another staging pass.

## Example

```yaml .pre-commit-config.yaml
repos:
  - repo: builtin
    hooks:
      - id: trailing-whitespace
        priority: 2
```

## Correction

```yaml .pre-commit-config.yaml
repos:
  - repo: builtin
    hooks:
      - id: trailing-whitespace
        stage_fixed: true
        priority: 2
```

This changes what gets committed. Review `--diff --select PREK111` and use
`--fix --allow-migration PREK111` to opt in. Keep other formatters and custom
commands under manual review. Manual runs leave fixes in the worktree. Use the
prek minimum in [PREK109](PREK109.md). Upstream pre-commit ignores this setting.

[`stage_fixed`]: https://prek.j178.dev/reference/configuration/#stage_fixed
