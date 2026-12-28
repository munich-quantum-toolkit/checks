# MLIR104 · clang-tidy-mirror

MQT compiler and binding code can share a clang-tidy policy. When either
`mlir/.clang-tidy` or `bindings/mlir/.clang-tidy` starts with the mirror
declaration below, check that both files exist and match byte for byte.
Independent configurations can differ.

## Example

In `mlir/.clang-tidy` the policy inherits the parent configuration.

```yaml mlir/.clang-tidy
# Mirror: mlir/.clang-tidy and bindings/mlir/.clang-tidy must stay identical.
InheritParentConfig: true
```

The copy in `bindings/mlir/.clang-tidy` disables inheritance.

```yaml bindings/mlir/.clang-tidy
# Mirror: mlir/.clang-tidy and bindings/mlir/.clang-tidy must stay identical.
InheritParentConfig: false
```

## Correction

After reviewing the difference, restore inheritance for the bindings too.

```yaml bindings/mlir/.clang-tidy
# Mirror: mlir/.clang-tidy and bindings/mlir/.clang-tidy must stay identical.
InheritParentConfig: true
```

Either side may contain the intended change, so this check never overwrites a
policy. The check compares the files themselves. Parent configurations may still
affect the effective set of checks.
