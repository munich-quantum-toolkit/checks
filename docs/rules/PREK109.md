# PREK109 · minimum-prek-version

Set [`minimum_prek_version`] in the active hook configuration. A developer using
`uvx prek` or a global install can bypass the development dependencies checked
by [PKG111](PKG111.md). Requiring prek 0.6.0 or newer in both places keeps older
runners from silently ignoring newer hook settings.

## Example

```yaml .pre-commit-config.yaml
repos:
  - repo: builtin
    hooks: [{id: check-yaml}]
```

## Correction

```yaml .pre-commit-config.yaml
minimum_prek_version: "0.6.0"

repos:
  - repo: builtin
    hooks: [{id: check-yaml}]
```

Run `uv tool install --upgrade prek` if you use a global install. Preview
`--diff --allow-migration PREK109` before raising the minimum. In `prek.toml`
set the key at the top level, or use `[tool.prek]` in `pyproject.toml`.
`minimum_pre_commit_version` applies to a different runner.

[`minimum_prek_version`]: https://prek.j178.dev/reference/configuration/#minimum_prek_version
