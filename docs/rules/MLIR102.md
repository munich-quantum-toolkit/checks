# MLIR102 · const-mlir-handle

MLIR handles refer to a mutable IR graph. Qualifying a copy of the handle with
`const` can prevent calls to its API while leaving the underlying IR mutable.
Follow [MLIR's guidance on const] and pass cheap handles by value.

## Example

```cpp
void record(mlir::Value input) {
  const mlir::Value value = input;
  emit(value);
}
```

## Correction

```cpp
void record(mlir::Value input) {
  mlir::Value value = input;
  emit(value);
}
```

The check recognizes explicit `Value`, `TypedValue`, `BlockArgument`,
`OpResult`, `ValueRange`, `OperandRange`, `ResultRange`, `ModuleOp`,
`Operation`, `Block` and `Region` declarations. Unqualified names need a visible
MLIR namespace or import. The syntax check cannot resolve arbitrary aliases or
deduce `auto`.

Preview the patch with `--select MLIR102 --diff`. The migration only removes
`const` from initialized local copies of cheap handles and views. Check overload
selection before applying `--fix --allow-migration MLIR102`. References,
pointers, data members and signatures require separate review.

[MLIR's guidance on const]: https://mlir.llvm.org/docs/Rationale/UsageOfConst/
