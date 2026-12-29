# CMAKE106 · empty-ctest-suite

CTest can return success when the build registered no tests or a filter matched
nothing. Require [noTestsAction] to be `error` so a green test job requires a
nonempty selection.

## Example

```json CMakePresets.json
{
  "version": 3,
  "testPresets": [
    { "name": "base", "hidden": true, "execution": { "timeout": 600 } },
    { "name": "debug", "inherits": "base", "configurePreset": "debug" }
  ]
}
```

## Correction

```json CMakePresets.json
{
  "version": 3,
  "testPresets": [
    { "name": "base", "hidden": true, "execution": { "timeout": 600, "noTestsAction": "error" } },
    { "name": "debug", "inherits": "base", "configurePreset": "debug" }
  ]
}
```

Use `--fix --allow-migration CMAKE106` to update the effective policy. The rule
follows test preset inheritance in order and edits a shared execution block
once. It skips files with external preset includes. Check jobs that deliberately
filter the test set before enabling the migration.

[noTestsAction]: https://cmake.org/cmake/help/latest/manual/cmake-presets.7.html#test-preset
