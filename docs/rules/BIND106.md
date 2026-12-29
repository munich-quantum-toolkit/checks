# BIND106 · stubgen-output-option

MQT Nox passes `--recursive` to nanobind and formats all the stubs in the
directory it selected. A second `--output-dir` (`-O`) can send the generated
files elsewhere. A single `--output-file` (`-o`) is incompatible with recursion.

## Example

```python
mqt.nox.stubs(session, modules=["mqt.demo._core"], stubgen_args=["-O", "generated"])
```

## Correction

```python
mqt.nox.stubs(session, modules=["mqt.demo._core"], output_dir="generated")
```

Choose a directory whose `.pyi` files should all be formatted. Use
`--fix --allow-migration BIND106` for a lone literal directory override inside
the project. This also handles a single string such as
`stubgen_args="--output-dir=generated"`. Review other flags, comments and
existing `output_dir` arguments manually.
