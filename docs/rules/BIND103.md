# BIND103 · stub-output-collision

[MQT Nox] passes a single output directory to nanobind. For native modules,
nanobind uses only the last component of each import name. Generating
`left.native` and `right.native` together can silently overwrite `native.pyi` or
mix two recursive stub trees.

## Example

```python
mqt.nox.stubs(session, modules=["left.native", "right.native"])
```

## Correction

```python
mqt.nox.stubs(session, modules=["left.native"], output_dir="python/left")
mqt.nox.stubs(session, modules=["right.native"], output_dir="python/right")
```

The check compares literal entries in one list or tuple. Remove duplicate
entries or give the extensions distinct destinations. [BIND104](BIND104.md)
checks coverage in the default layout.

[MQT Nox]: https://github.com/munich-quantum-toolkit/nox/blob/v1.1.0/src/mqt/nox/_sessions.py
