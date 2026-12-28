# BIND107 · missing-stub-pattern-file

nanobind opens each pattern file before generating stubs. Moving a file without
updating `mqt.nox.stubs` breaks the session.

## Example

```python
mqt.nox.stubs(
    session,
    modules=["mqt.demo._native"],
    stubgen_args=["--pattern-file", "bindings/qdmi/patterns.txt"],
)
```

```text bindings/patterns.txt
mqt\.demo\._native\.count$:
    def count() -> int: ...
```

## Correction

```python
mqt.nox.stubs(
    session,
    modules=["mqt.demo._native"],
    stubgen_args=["--pattern-file", "bindings/patterns.txt"],
)
```

The check follows literal `-p` and `--pattern-file` arguments for `.txt` files
under `bindings/` using the visible filenames. Ignored files and symlinks are
outside this inventory. When exactly one reference and one file have the same
basename, review the target before using `--fix --allow-migration BIND107`.
Regenerate the stubs to confirm that the replacement patterns still apply.
