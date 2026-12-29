# LINT105 · ruff-namespace-directory

Ruff's [namespace-packages] takes directories relative to the configuration
file. A bare import name can point to an empty location, so Ruff misses package
boundaries and sorts first-party imports as third-party imports.

## Example

```toml
[build-system]
build-backend = "uv_build"

[project]
import-namespaces = [ "mqt" ]

[tool.uv.build-backend]
module-name = "mqt.example"

[tool.ruff]
namespace-packages = [ "mqt" ]
```

## Correction

```toml
[build-system]
build-backend = "uv_build"

[project]
import-namespaces = [ "mqt" ]

[tool.uv.build-backend]
module-name = "mqt.example"

[tool.ruff]
namespace-packages = [ "src/mqt" ]
```

Use `--fix --allow-migration LINT105` when the project declares a single
top-level namespace and the build layout identifies its directory. The rule
reads `uv_build` module settings, Maturin's Python source and module name, or
scikit-build-core's wheel package list. A parent directory covers nested
namespaces. Review import sorting and unused suppressions with
`ruff check --no-fix` after migrating.

[namespace-packages]: https://docs.astral.sh/ruff/settings/#namespace-packages
