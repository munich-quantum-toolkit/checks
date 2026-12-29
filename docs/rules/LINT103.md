# LINT103 · ruff-docstring-code-format

Use [Ruff's formatter] for Python code in docstrings. This keeps examples
consistent with the surrounding code without maintaining a separate style for
doctests, Markdown fences or reStructuredText blocks.

## Example

```toml pyproject.toml
[tool.ruff.format]
quote-style = "double"
```

## Correction

```toml pyproject.toml
[tool.ruff.format]
docstring-code-format = true
quote-style = "double"
```

`--fix --allow-migration LINT103` updates the active Ruff configuration. Check
the result with `ruff format --diff` and rerun doctests before applying
formatter changes. As for [LINT101](LINT101.md), set the option explicitly even
when inheriting settings.

[Ruff's formatter]: https://docs.astral.sh/ruff/formatter/#docstring-formatting
