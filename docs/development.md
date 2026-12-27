# Developing MQT Checks

MQT Checks is developed by [MQSC](https://mq.sc) with coding agents. Maintainers
decide which conventions to adopt, review diffs and authorize publication. See
the [AI usage guidelines](ai_usage.md).

Use stable Rust, a C compiler for the Python grammar and uv. Start with a
failing example. Cargo tests run offline once the dependencies are cached.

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
   `cargo test --test catalog` checks the fenced examples and exact edit.
4. Exercise edge cases with `cargo test --test cli`. Test unrelated content,
   already-correct inputs and repeated fixes. Use a diagnostic alone whenever
   the intended repair is ambiguous.
5. Inspect the impact report and summarize meaningful behavior changes in
   [the changelog](../CHANGELOG.md). Preserve rule codes across releases.

## Compare real repositories

The pinned corpus contains public MQT projects. Fetching is separate from
analysis. Place the corpus outside your working tree. Only fetch into an empty
directory you control. No project code needs to run.

```sh
uv run scripts/impact.py ../checks-corpus --fetch
cargo build --release --locked
uv run scripts/impact.py ../checks-corpus
```

The last command checks all registered rules in isolation and writes a JSON
report and a patch for each project in `target/impact`. Add
`--baseline /path/to/previous/mqt-checks` to compare diagnostics and proposed
edits with another executable. The pinned inputs cover Markdown and root Nox and
TOML files. Extend the sparse checkout when adding a new input type.

Pull requests that trigger the native matrix include an `impact` artifact. Open
`changes.txt` to compare the candidate against the PR base.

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

During the `0.0.x` series, pin an exact version in consumers. Prepare the next
patch in `Cargo.toml`, update `Cargo.lock` and the uvx pin in
`.pre-commit-hooks.yaml`, and document the impact of rule and migration changes.
Use the [upgrade guide](../UPGRADING.md) for changes requiring user action.

A maintainer creates a signed `vX.Y.Z` tag at the approved revision. Dispatch CD
on that existing tag after configuring PyPI Trusted Publishing for the `pypi`
environment. CD checks the tag against Cargo, runs CI, verifies the five wheels,
attests them and publishes them. GitHub release archives contain the same
executables. Pushing a commit or tag alone does not publish a release.
