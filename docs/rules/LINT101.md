# LINT101 · ruff-select-all

Start with Ruff's `ALL` selector to pick up new rules on upgrades. Keep narrow
exceptions in `ignore` or `per-file-ignores`. A specific selection can take
precedence over a broader ignore, so the migration retains existing selectors.

## Example

```toml
[tool.ruff.lint]
select = ["F401"]
ignore = ["F"]
```

## Correction

```toml
[tool.ruff.lint]
select = ["ALL", "F401"]
ignore = ["F"]
```

The rule checks explicit `lint.select` and `lint.extend-select` lists in the
first available root configuration in [Ruff's search order]. It skips inherited
settings using `extend`. Review blanket ignores of `ALL` manually. Preview with
`--diff`, then use `--fix --allow-migration LINT101` and run
`ruff check --no-fix`. Resolve additional diagnostics before running an
automatic formatter or fixer.

[Ruff's search order]: https://docs.astral.sh/ruff/configuration/#config-file-discovery
