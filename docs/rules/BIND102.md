# BIND102 · stubs-module-list

`mqt.nox.stubs` adds one `--module` argument per entry in `modules`. Passing a
string sends individual characters to the stub generator.

## Example

```python
mqt.nox.stubs(session, modules="mqt.demo.extension")
```

## Correction

```python
mqt.nox.stubs(session, modules=["mqt.demo.extension"])
```

`--fix` wraps a single literal import name in a list. A missing or empty
sequence requires an explicit name. Dynamic arguments are left alone.
