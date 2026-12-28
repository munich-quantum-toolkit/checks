# CMAKE103 · unknown-documented-preset

CMake looks up configure, build and test [presets] separately. A documented
`cmake --preset release` can work while `ctest --preset release` fails. Check
examples in the root `README.md` and `AGENTS.md` and under `docs/` or `doc/`
when the repository ships `CMakePresets.json`.

## Example

```json CMakePresets.json
{
  "version": 3,
  "configurePresets": [{ "name": "release", "generator": "Ninja" }],
  "testPresets": [{ "name": "release", "configurePreset": "release" }]
}
```

```markdown AGENTS.md
Run `ctest --preset Release`.
```

## Correction

```markdown AGENTS.md
Run `ctest --preset release`.
```

The check reads inline code and shell blocks with direct `cmake --preset`,
`cmake --build --preset` and `ctest --preset` commands. It leaves shell
variables, wrapper scripts and repositories with included preset files alone.
Hidden presets cannot be selected. Platform conditions stay with CMake.

Use `--diff --allow-migration CMAKE103` to review case changes when exactly one
visible name matches the command's stage.

[presets]: https://cmake.org/cmake/help/latest/manual/cmake-presets.7.html
