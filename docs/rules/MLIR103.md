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

This warning applies to explicit declarations. Accessors named `module()`, uses
of an existing variable and unrelated C++ types are outside the check. Use a
symbol rename to update references without touching another scope.
