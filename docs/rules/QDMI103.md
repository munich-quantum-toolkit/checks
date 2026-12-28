# QDMI103 · overlapping-manifest-anchors

[MQT Core](QDMI101.md) searches recursively below every advertised module in a
distribution. A parent and its child can send the same manifest to the driver
twice. Two names for the same module have the same effect.

## Example

```toml
[project.entry-points."mqt.core.qdmi.manifests"]
demo = "demo.qdmi"
simulator = "demo.qdmi.simulator"
```

## Correction

```toml
[project.entry-points."mqt.core.qdmi.manifests"]
demo = "demo.qdmi"
```

The check warns about each redundant search root. Decide whether one broad entry
or several independent package roots should be public. The check never removes
an entry point.
