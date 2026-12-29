# MLIR105 · llvm-present-cast

Use LLVM's presence-aware helpers for nullable pointers and MLIR handles.
[LLVM's casting utilities] forward `dyn_cast_or_null`, `cast_or_null` and
`isa_and_nonnull` to `dyn_cast_if_present`, `cast_if_present` and
`isa_and_present` respectively. The newer spellings cover absent values even
when the argument is a wrapper.

## Example

```cpp
auto parent(mlir::Operation *op) {
  return mlir::dyn_cast_or_null<mlir::ModuleOp>(op->getParentOp());
}
```

## Correction

```cpp
auto parent(mlir::Operation *op) {
  return mlir::dyn_cast_if_present<mlir::ModuleOp>(op->getParentOp());
}
```

Review `--select MLIR105 --diff` and rebuild after applying
`--fix --allow-migration MLIR105`. The migration updates direct calls qualified
with `llvm::` or `mlir::` and unqualified calls where both MLIR names appear
visible. The syntax check cannot resolve overloads or macros from included
files.

[LLVM's casting utilities]: https://github.com/llvm/llvm-project/blob/llvmorg-23.1.0/llvm/include/llvm/Support/Casting.h#L675-L763
