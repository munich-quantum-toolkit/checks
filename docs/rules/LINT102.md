# LINT102 · ty-all-errors

Enable all ty rules as errors and give individual rules a different severity
when needed. Promoting warnings to errors leaves rules that are disabled by
default switched off. Projects with `[project]` or `[dependency-groups]` need an
explicit policy, even when no ty settings exist yet.

## Example

```toml
[tool.ty.rules]
division-by-zero = "ignore"
```

## Correction

```toml
[tool.ty.rules]
all = "error"
division-by-zero = "ignore"
```

Review new diagnostics with `ty check` after `--fix --allow-migration LINT102`.
The check follows [ty's root configuration precedence]. Use `[rules]` in
`ty.toml` and `[tool.ty.rules]` in `pyproject.toml`. Existing per-rule and
per-file exceptions stay in place.

[ty's root configuration precedence]: https://docs.astral.sh/ty/configuration/
