# PREK110 · merge-conflict-markers

By default the standard [merge conflict hook] can pass without checking a single
file outside a merge. Conflict markers can also arrive in a patch, a cherry-pick
or a copied file. Check for them on every commit.

## Example

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/pre-commit/pre-commit-hooks
    rev: v6.0.0
    hooks:
      - id: check-merge-conflict
        priority: 0
```

## Correction

```yaml .pre-commit-config.yaml
repos:
  - repo: https://github.com/pre-commit/pre-commit-hooks
    rev: v6.0.0
    hooks:
      - id: check-merge-conflict
        args: [--assume-in-merge]
        priority: 0
```

The rule applies to projects using `pre-commit-hooks` or prek's built-in hooks.
Use `--fix --allow-migration PREK110` to update a plain hook or add it to a
standard YAML list. Run `uvx prek run check-merge-conflict --all-files` after
the change. If CI uses pre-commit, also run
`uvx pre-commit run check-merge-conflict --all-files`. The Python hook flags
legacy headings underlined with exactly seven equals signs. [DOC108](DOC108.md)
covers migrating those pages to Markdown.

[merge conflict hook]: https://github.com/pre-commit/pre-commit-hooks/tree/v6.0.0#check-merge-conflict
