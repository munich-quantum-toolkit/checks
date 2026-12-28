# BIND105 · shadowed-stub-pattern

Nanobind applies the first matching pattern. A second identical query in the
same file never runs, even if its replacement describes a different signature.

## Example

```python
mqt.nox.stubs(
    session,
    modules=["mqt.demo._native"],
    stubgen_args=["--pattern-file", "bindings/patterns.txt"],
)
```

```text bindings/patterns.txt
mqt\.demo\._native\.count$:
    def count() -> int: ...

mqt\.demo\._native\.count$:
    def count() -> float: ...
```

## Correction

```text bindings/patterns.txt
mqt\.demo\._native\.count$:
    def count() -> int: ...

```

Check which signature the extension actually exposes. Move any intended changes
to the first block before running `--fix --allow-migration BIND105`. The
migration removes the unreachable block and leaves commented blocks for review.

This rule compares exact queries in text files under `bindings/` passed
literally to `mqt.nox.stubs`. Distinct expressions can also overlap. Run the
stubs session to check their behavior.
