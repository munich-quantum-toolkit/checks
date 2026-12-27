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

After the release changes land, sign the tag on the approved `main` commit. For
example, to release `0.0.1` from an up-to-date checkout of `main`, run

```sh
git tag -s v0.0.1 -m "MQT Checks 0.0.1"
git verify-tag v0.0.1
git push origin refs/tags/v0.0.1
gh workflow run cd.yml --ref main -f version=0.0.1
```

CD checks the Cargo version and runs CI. Review the five wheel artifacts before
approving the `release` deployment. GitHub must verify the tag signature and the
tag must point to the tested commit. The `pypi` job attests and uploads the
wheels via Trusted Publishing. The GitHub release contains the same executables.
