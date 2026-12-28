# LINT101 · ruff-select-all

Start with Ruff's `ALL` selector to pick up new rules on upgrades. Keep narrow
exceptions in `ignore` or `per-file-ignores`. Python projects with `[project]`
or `[dependency-groups]` must declare their selection even when they inherit a
configuration with `extend`.

## Example

```toml
[tool.ruff.lint]
select = ["ANN", "B", "F"]
ignore = ["B006"]
```

## Correction

```toml
[tool.ruff.lint]
select = [ "ALL" ]
ignore = ["B006"]
```

The check follows [Ruff's search order] and accepts `select` or `extend-select`.
A project without Python metadata is checked if it has a Ruff configuration.

Preview with `--diff`. The migration replaces a redundant list, including its
comments. It keeps selectors that can override broader ignores, such as `F401`
with `ignore = ["F"]`, and preserves explicit selections for inherited settings,
explicit preview rules and docstring conventions. Review a blanket ignore of
`ALL` manually.

Use `--fix --allow-migration LINT101`, then run `ruff check --no-fix` before
allowing Ruff to edit files.

[Ruff's search order]: https://docs.astral.sh/ruff/configuration/#config-file-discovery
