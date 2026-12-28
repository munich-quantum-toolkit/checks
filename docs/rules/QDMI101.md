# QDMI101 · invalid-manifest-anchor

[MQT Core] searches the installed distribution below each module named in
`mqt.core.qdmi.manifests`. Every component must be a Python identifier. Paths,
callable references and extras make Core skip the entry point.

## Example

```toml
[project.entry-points."mqt.core.qdmi.manifests"]
demo = "demo/qdmi"

[tool.scikit-build.wheel]
install-dir = "demo/qdmi/data"
```

## Correction

```toml
[project.entry-points."mqt.core.qdmi.manifests"]
demo = "demo.qdmi"

[tool.scikit-build.wheel]
install-dir = "demo/qdmi/data"
```

`--fix --allow-migration QDMI101` converts a single literal package path when
the wheel install directory confirms it. Check the installed wheel for a
`.qdmi.json` file below that module. A corrected entry can make a previously
undiscovered device visible.

[MQT Core]: https://github.com/munich-quantum-toolkit/core/blob/v4.3.0/python/mqt/core/_qdmi_discovery.py
