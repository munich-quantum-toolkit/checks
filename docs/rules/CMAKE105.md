# CMAKE105 · standard-cmake-presets

Keep the same commands available in every CMake project. Contributors and CI can
then run `cmake --preset debug`, `cmake --build --preset debug` and
`ctest --preset debug` in a fresh checkout. The `release` and `coverage` presets
follow the same pattern. The `lint` preset needs configure and build steps to
prepare headers and a compilation database.

## Example

A root project has no shared build or test configuration.

```cmake CMakeLists.txt
cmake_minimum_required(VERSION 3.28)
project(example LANGUAGES CXX)
```

```json CMakePresets.json
{ "version": 3 }
```

## Correction

```json CMakePresets.json
{
  "version": 3,
  "configurePresets": [
    {
      "name": "base",
      "hidden": true,
      "generator": "Ninja",
      "binaryDir": "${sourceDir}/build/${presetName}"
    },
    { "name": "debug", "inherits": "base", "cacheVariables": { "CMAKE_BUILD_TYPE": "Debug" } },
    { "name": "release", "inherits": "base", "cacheVariables": { "CMAKE_BUILD_TYPE": "Release" } },
    { "name": "coverage", "inherits": "debug", "cacheVariables": { "ENABLE_COVERAGE": "ON" } },
    { "name": "lint", "inherits": "debug", "cacheVariables": { "CMAKE_EXPORT_COMPILE_COMMANDS": "ON" } }
  ],
  "buildPresets": [
    { "name": "debug", "configurePreset": "debug" },
    { "name": "release", "configurePreset": "release" },
    { "name": "coverage", "configurePreset": "coverage" },
    { "name": "lint", "configurePreset": "lint" }
  ],
  "testPresets": [
    { "name": "debug", "configurePreset": "debug" },
    { "name": "release", "configurePreset": "release" },
    { "name": "coverage", "configurePreset": "coverage" }
  ]
}
```

Choose the generator and cache variables for your project. Hidden presets can
supply defaults. Only visible names count. Files with `include` can import names
from other files, so the check leaves their contents to CMake. [CI110](CI110.md)
checks the names actually used by reusable workflows.
