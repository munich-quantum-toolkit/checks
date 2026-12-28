# QISKIT103 · duplicate-adapter-minor

MQT builds one translation unit per Qiskit minor. Two registrations for
different patch releases of the same minor select the same factory and source
file, even if they request different headers.

## Example

```cpp bindings/mlir/Target/Qiskit/SupportedVersions.inc
MQT_QISKIT_VERSION(5, 0, 2.5.0, ">=2.5.0,<3.0.0")
MQT_QISKIT_VERSION(5, 1, 2.5.1, ">=2.5.1,<3.0.0")
```

## Correction

```cpp bindings/mlir/Target/Qiskit/SupportedVersions.inc
MQT_QISKIT_VERSION(5, 0, 2.5.0, ">=2.5.0,<3.0.0")
```

Keep the reviewed minimum for each adapter. Ranges for distinct minors can
overlap because the newest eligible adapter wins.
