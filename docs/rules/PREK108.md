# PREK108 · validate-pyproject-hook

The [schema-store hook] checks Python package metadata, including the actual
[Trove classifiers] accepted by PyPI. Use its bundled validator so classifier
updates reach all projects through hook updates. [PKG107](PKG107.md) and
[PKG112](PKG112.md) catch valid labels that conflict with project policy.

## Example

```toml
[project]
name = "mqt-example"
version = "1.0"
classifiers = ["Typing :: Typed"]
```

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/henryiii/validate-pyproject-schema-store
    rev: 2026.12.19
    hooks:
      - id: validate-pyproject
        stages: [manual]
```

## Correction

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/henryiii/validate-pyproject-schema-store
    rev: 2026.12.19
    hooks:
      - id: validate-pyproject
```

Keep the default `validate-pyproject[all]` dependency and pass the root
`pyproject.toml` to the hook at pre-commit. Use simple regular expressions or
prek globs for file selection. Patterns outside Rust's `regex` syntax need
review. Checks inspects the active hook configuration offline. Run
`prek run --files pyproject.toml` to validate the metadata itself.

[schema-store hook]: https://github.com/henryiii/validate-pyproject-schema-store
[Trove classifiers]: https://pypi.org/classifiers/
