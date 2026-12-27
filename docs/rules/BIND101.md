# BIND101 · missing-nanobind

`mqt.nox.stubs` installs the `build` dependency group and runs
`nanobind.stubgen`. A package listed only in `build-system.requires` can be
available during an isolated wheel build but absent from the Nox session.
`nanobind-backend` is a separate distribution.

## Example

```python
mqt.nox.stubs(session, modules=["mqt.demo.extension"])
```

```toml
[build-system]
requires = ["nanobind~=3.1.0", "scikit-build-core"]

[dependency-groups]
build = ["cmake", "scikit-build-core"]
```

## Correction

```toml
[build-system]
requires = ["nanobind~=3.1.0", "scikit-build-core"]

[dependency-groups]
build = ["cmake", "nanobind~=3.1.0", "scikit-build-core"]
```

The check follows included groups. For plain arrays,
`--fix --allow-migration BIND101` copies a single unambiguous nanobind
requirement from the build system. Run `uv lock` and regenerate stubs after
reviewing the change. [NOX101](NOX101.md) covers a missing build group.
