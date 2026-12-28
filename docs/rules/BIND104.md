# BIND104 · missing-extension-stub

[MQT Nox] derives the default output directory for nanobind stubs from
`project.name`. A renamed extension can leave its checked-in stub behind. For
each literal module, look for a flat stub or a recursive package stub in that
directory. The check only inspects filenames.

## Example

A project has the following `pyproject.toml`, `python/mqt/demo/_native.pyi` and
`noxfile.py`.

```toml
[project]
name = "mqt-demo"
```

```pyi
def answer() -> int: ...
```

```python
mqt.nox.stubs(session, modules=["mqt.demo._old"])
```

## Correction

```python
mqt.nox.stubs(session, modules=["mqt.demo._native"])
```

Check the actual import name before changing the session. If the name is
correct, regenerate and commit `_native.pyi` or `_native/__init__.pyi`. For the
usual MQT session run `uvx nox -s stubs`.

This warning assumes native extensions and checked-in stubs. It skips custom
output directories and unresolved generator arguments. The real stubs session
checks the generated API.

[MQT Nox]: https://github.com/munich-quantum-toolkit/nox/blob/v1.1.0/src/mqt/nox/_sessions.py
