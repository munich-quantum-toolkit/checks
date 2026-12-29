# PREK107 · rumdl-reference-checks

Run rumdl on Markdown at pre-commit and enable
[MD052 shortcut references](https://rumdl.dev/md052/). That lets the same tool
catch missing PR links like `[#42]` and contributor links like `[**@Ada**]` in
both release files and the rest of the documentation.

## Example

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/rvben/rumdl-pre-commit
    rev: v0.4.3
    hooks:
      - id: rumdl
        args: [--fix]
```

```toml .rumdl.toml
[MD052]
shortcut-syntax = false
```

## Correction

```toml .rumdl.toml
[MD052]
shortcut-syntax = true
```

Use the `rumdl` check hook with repository-wide configuration. Keep rule
selection in the config file so the editor, CLI and hooks agree. A formatter
alone cannot report unresolved links. Remove contradictory MD052 exclusions even
when another selector would take priority.

The check looks for `.rumdl.toml`, `rumdl.toml`, `.config/rumdl.toml` or
`[tool.rumdl]` in `pyproject.toml`. It also runs on a root `README.md`,
`CHANGELOG.md` or `UPGRADING.md` when those files are absent. Review `--diff`
before opting into `--fix --allow-migration PREK107`. Hook installation and
explicit rule exclusions need review. The check does not interpret arbitrary
file filters.

Dotted labels like `[0.0.1]` can look like configuration names to rumdl. Use
`[0.0.1][]` for explicit collapsed references or test the release links when
preparing a version.
