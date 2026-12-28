# QISKIT104 · adapter-test-minimum

Python chooses Qiskit translation tests from the version range at the end of
each adapter registration. A stale lower bound can skip supported versions or
run tests before the adapter is available.

## Example

```cpp bindings/mlir/Target/Qiskit/SupportedVersions.inc
MQT_QISKIT_VERSION(6, 0, 2.6.0, ">=2.6.1,<3.0.0")
```

## Correction

```cpp bindings/mlir/Target/Qiskit/SupportedVersions.inc
MQT_QISKIT_VERSION(6, 0, 2.6.0, ">=2.6.0,<3.0.0")
```

Review the change in test coverage and use `--fix --allow-migration QISKIT104`.
Only the generated `>=2.x.y,<3.0.0` form qualifies. The dispatcher and vendored
release must agree and the minor must have one registration.
