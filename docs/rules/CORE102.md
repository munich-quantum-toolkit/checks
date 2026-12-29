# CORE102 · stale-core-exclusion

When the Core wheel supplies a shared library, a consumer can exclude that
library from Linux wheel repair. An outdated filename can cause auditwheel to
bundle another copy. The repair needs matching build and runtime pins. If the
local `build` group directly declares Core, its pin must agree too. Ambiguous
group names or requirements need manual review.

## Example

```toml
[build-system]
requires = ["mqt-core~=3.12.0"]

[project]
dependencies = ["mqt-core~=3.12.0"]

[tool.cibuildwheel.linux]
repair-wheel-command = "auditwheel repair -w {dest_dir} {wheel} --exclude libmqt-core-ir.so.3.11"
```

## Correction

```toml
[build-system]
requires = ["mqt-core~=3.12.0"]

[project]
dependencies = ["mqt-core~=3.12.0"]

[tool.cibuildwheel.linux]
repair-wheel-command = "auditwheel repair -w {dest_dir} {wheel} --exclude libmqt-core-ir.so.3.12"
```

Check the actual SONAME in the provider wheel and resolve any
[requirement disagreements](CORE101.md) first. With matching build and runtime
requirements on Core 3.x, `--fix --allow-migration CORE102` updates only the
numeric suffix of a literal `--exclude` argument. Newer Core wheels can use
unversioned names or different libraries. Those need manual review.

The check covers direct `auditwheel repair` commands in cibuildwheel settings.
It leaves shell scripts, patterns and unversioned exclusions alone.
