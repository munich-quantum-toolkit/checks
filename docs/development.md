# Developing MQT Checks

MQT Checks is developed by [MQSC](https://mq.sc) with coding agents. Maintainers
decide which conventions to adopt, review diffs and authorize publication. See
the [AI usage guidelines](ai_usage.md).

Use Rust 1.98 or newer, a C compiler for the Python and CMake grammars and uv.
Start with a failing example. Cargo tests run offline once the dependencies are
cached.

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
uv run --locked --only-dev prek run --all-files
```

## Add a rule

1. Reproduce the problem with a minimal input and find a valid counterexample.
   Check whether an existing tool can already make the decision.
2. Follow the closest module in `src/rules`. Choose a stable code and slug.
   Register the rule in `src/rules/mod.rs`. Keep analysis independent of file
   writes and command execution.
3. Write the rule page in `docs/rules`. Include an example, a correction and any
   cases where an automatic edit could change intent. The CLI embeds this page.
   Link it from the [rule families](usage.md#rule-families). Put each input in a
   fenced block under **Example** and the corrected file under **Correction**.
   `cargo test --test catalog` runs both through the CLI and checks exact edits.
4. Exercise edge cases with `cargo test --test cli`. Test unrelated content,
   already-correct inputs and repeated fixes. Use a diagnostic alone whenever
   the intended repair is ambiguous.
5. Inspect the impact report. Add an entry under **New rules** in
   [the changelog](../CHANGELOG.md) using the existing format. Include the
   author and add the PR reference once assigned. Preserve rule codes across
   releases.

## Compare real repositories

The pinned corpus contains public MQT and MQSC projects. Fetching is separate
from analysis. Place the corpus outside your working tree. Start with an empty
directory you control. Rerun `--fetch` to resume interrupted downloads. Existing
checkouts stay untouched. No project code needs to run.

```sh
uv run scripts/impact.py ../checks-corpus --fetch
cargo build --release --locked
uv run scripts/impact.py ../checks-corpus
```

The last command checks all registered rules in isolation and writes a JSON
report and a patch for each project in `target/impact`. Add
`--baseline /path/to/previous/mqt-checks` to compare diagnostics and proposed
edits with another executable. The pinned inputs cover Markdown,
reStructuredText pages under `docs/` and `doc/`, root Nox and TOML files, GitHub
workflows, hook and Renovate configurations, Python stubs under `python/`, C and
C++ sources, `CMakePresets.json`, the MLIR `.clang-tidy` pair,
`.devcontainer/Dockerfile` and `cmake/{ExternalDependencies,SetupMLIR}.cmake`.
When adding an input type, extend the sparse checkout and fetch into a fresh
directory.

The CI job summary and `changes.txt` in the `impact` artifact show rule changes,
added and removed findings per project, and how many offer fixes. A changed
finding counts as a removal and an addition, even when the totals stay the same.
Open `details.txt` for the full comparison with the PR base. The local
`--baseline` command prints the same summary and writes the same detailed diff.

Treat the report as a review aid. A clean run cannot establish correctness on
unseen syntax. Capture any surprising case as a small regression test.

## Verify the package

Use an empty output directory. Both hook runners exercise the same staged file
with a separate unstaged edit on Linux.

```sh
uv run --locked --only-group build maturin build --release --locked --out dist
uv publish --dry-run --trusted-publishing never
uv run scripts/smoke.py dist
uv run --locked --only-dev scripts/hooks.py dist
```

The smoke test checks the installed executable outside the checkout. The hook
test resolves the unpublished wheel from the local directory using a private
cache. It leaves the repository index alone.

## Releases

Set the release version with `uv version X.Y.Z`. The wheel, CLI and JSON reports
read the version from `pyproject.toml`. Update the uvx pin in
`.pre-commit-hooks.yaml` and the examples in the README and usage guide. Update
the [changelog](../CHANGELOG.md) and [upgrade guide](../UPGRADING.md) with the
release date and links.

Once the release changes land on `main`, dispatch CD with the version number.
For the first release, run

```sh
gh workflow run cd.yml --ref main -f version=0.0.1
```

Review the source distribution, five wheels and native archives before approving
the `release` deployment. The shared MQT workflow creates the GitHub release and
tag, so leave the tag available. The `pypi` job uses Trusted Publishing. After
publication, review the automatic development version bump PR.
