# LINT104 · redundant-ruff-preview

Set Ruff's [preview mode] once. A repeated formatter or linter setting overrides
both later edits to the root value and command-line overrides like
`--config preview=false`.

## Example

```toml
[tool.ruff]
preview = true

[tool.ruff.format]
preview = true
docstring-code-format = true
```

## Correction

```toml
[tool.ruff]
preview = true

[tool.ruff.format]
docstring-code-format = true
```

Use `--fix --allow-migration LINT104` to remove matching `format.preview` and
`lint.preview` lines. Check any scripts that override `preview`. Different
settings for the two tools and configurations with `extend` stay intact. Review
comments and inline tables by hand.

[preview mode]: https://docs.astral.sh/ruff/preview/#enabling-preview-mode
