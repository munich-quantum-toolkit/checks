# MLIR103 · module-handle-name

Use `moduleOp` for an MLIR `ModuleOp` handle. It distinguishes the operation
from a C++ module and follows the naming convention of MQT compiler code.

## Example

```cpp
void run(mlir::ModuleOp module) {
  lower(module);
}
```

## Correction

```cpp
void run(mlir::ModuleOp moduleOp) {
  lower(moduleOp);
}
```

Review `--select MLIR103 --diff` before using `--fix --allow-migration MLIR103`.
The migration renames plain function and lambda parameters whose uses are direct
arguments or member accesses. It skips ambiguous scopes, apparent macros,
Doxygen parameter references and collisions with `moduleOp`.

This is a syntax check. Use a compiler-aware rename for the remaining warnings
and rebuild to check for names or macros introduced by headers.
