# MLIR101 · redundant-parse-verification

MLIR verifies input by default in both `parseSourceFile` and
`parseSourceString`. After a successful parse, an immediate assertion that the
same operation verifies repeats that work.

## Example

```cpp
void testParse() {
  auto parsed = mlir::parseSourceFile<mlir::ModuleOp>(file, &context);
  ASSERT_TRUE(parsed);
  EXPECT_FALSE(mlir::failed(mlir::verify(parsed.get())));
  ASSERT_TRUE(succeeded(qco::verifyLinearity(*parsed)));
}
```

## Correction

```cpp
void testParse() {
  auto parsed = mlir::parseSourceFile<mlir::ModuleOp>(file, &context);
  ASSERT_TRUE(parsed);
  ASSERT_TRUE(succeeded(qco::verifyLinearity(*parsed)));
}
```

Review the parser and verifier bindings before running
`--fix --allow-migration MLIR101`. The check requires an adjacent `ASSERT_TRUE`
guard and a success assertion on the same handle. It accepts a context address,
a context pointer's `.get()` or a direct `ParserConfig` with verification left
on. It preserves deferred verification, checks after mutations, comments and
independent invariants such as linearity.
