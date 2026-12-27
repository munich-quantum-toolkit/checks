# MLIR101 · redundant-parse-verification

Passing an MLIR context to `parseSourceString<ModuleOp>` selects the default
parser configuration. A successful parse has already verified the module. The
immediate second verification repeats that work.

## Example

```cpp
void testParse() {
  auto module = mlir::parseSourceString<mlir::ModuleOp>(source, &context);
  ASSERT_TRUE(module);
  EXPECT_TRUE(mlir::succeeded(mlir::verify(*module)));
  ASSERT_TRUE(succeeded(qco::verifyLinearity(*module)));
}
```

## Correction

```cpp
void testParse() {
  auto module = mlir::parseSourceString<mlir::ModuleOp>(source, &context);
  ASSERT_TRUE(module);
  ASSERT_TRUE(succeeded(qco::verifyLinearity(*module)));
}
```

Review the parser and verifier bindings before running
`--fix --allow-migration MLIR101`. The check recognizes a direct context address
or a context pointer's `.get()` and three adjacent statements in a C++ block. It
leaves custom parser configurations, later checks after mutations, independent
invariants and assertions with comments alone.
