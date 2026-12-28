# QDMI102 · disjoint-manifest-directory

A provider may install its QDMI device library and manifest together through
CMake. If the scikit-build-core wheel install directory and the
[advertised package](QDMI101.md) are in separate trees, MQT Core can miss the
manifest.

## Example

```toml
[project.entry-points]
"mqt.core.qdmi.manifests".demo = "demo.old"

[tool.scikit-build.wheel]
install-dir = "demo/qdmi/data"
```

## Correction

```toml
[project.entry-points]
"mqt.core.qdmi.manifests".demo = "demo.qdmi"

[tool.scikit-build.wheel]
install-dir = "demo/qdmi/data"
```

This warning accepts either directory as an ancestor of the other. It leaves
conditional overrides and computed paths alone. Check the wheel file list before
changing either declaration. Projects that ship manifests as separate package
data may ignore this rule.
