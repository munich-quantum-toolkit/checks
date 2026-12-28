# QISKIT102 · adapter-header-version

CMake selects the Qiskit C API headers from the release string. The C++
dispatcher builds its minimum from the minor and patch in the same
`MQT_QISKIT_VERSION` registration. Both can compile even if they disagree.

## Example

```cpp bindings/mlir/Target/Qiskit/SupportedVersions.inc
MQT_QISKIT_VERSION(6, 0, 2.5.0, ">=2.6.0,<3.0.0")
```

## Correction

```cpp bindings/mlir/Target/Qiskit/SupportedVersions.inc
MQT_QISKIT_VERSION(6, 0, 2.6.0, ">=2.6.0,<3.0.0")
```

Confirm which SDK the adapter implements before correcting the registration.
Minor and patch occupy one byte each. Use decimal values from 0 through 255
without leading zeros.
