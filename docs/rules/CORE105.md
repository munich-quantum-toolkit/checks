# CORE105 · documented-mlir-sdk

Keep the installation guide's default MLIR SDK version in sync with
`cmake/SetupMLIR.cmake`. Changing either file checks both.

## Example

CMake selects a newer patch.

```cmake cmake/SetupMLIR.cmake
set(MQT_MLIR_MIN_VERSION "23.1" CACHE STRING "Required MLIR release series")
set(MQT_CORE_MLIR_VERSION "23.1.8" CACHE STRING "LLVM/MLIR version to download")
```

The settings table in `docs/installation.md` still lists the previous default.

```markdown docs/installation.md
| Setting                 | Default  |
| ----------------------- | -------- |
| `MQT_CORE_MLIR_VERSION` | `23.1.7` |
```

## Correction

```markdown docs/installation.md
| Setting                 | Default  |
| ----------------------- | -------- |
| `MQT_CORE_MLIR_VERSION` | `23.1.8` |
```

The safe fix changes just the version in the default cell. It requires one
matching row and a consistent, literal CMake configuration. Examples in code
blocks and compiler versions in prose are left alone.
