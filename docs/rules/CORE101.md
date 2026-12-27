# CORE101 · incompatible-core-requirements

A native extension builds against MQT Core from `build-system.requires`.
Installing a different release line at runtime can leave its shared libraries
unavailable. The local `build` dependency group can also select a different line
when building without isolation.

## Example

```toml
[build-system]
requires = ["mqt-core~=3.12.0"]

[project]
dependencies = ["mqt-core~=3.11.0"]
```

## Correction

```toml
[build-system]
requires = ["mqt-core~=3.12.0"]

[project]
dependencies = ["mqt-core~=3.12.0"]
```

Choose the target release line and rebuild the wheel. The check compares a
single unconditional `~=X.Y.Z`, `==X.Y.Z` or `==X.Y.*` requirement per list. It
allows patch differences and projects that use Core only at build time. Markers,
ranges and indirect group references need separate review.
