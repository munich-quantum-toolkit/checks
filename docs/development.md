# Developing MQT Checks

See [Working with coding agents](ai_usage.md) for delegated work and disclosure.

Use Rust 1.98 or newer, a C compiler for the tree-sitter grammars and uv. Start
with a failing example. Cargo tests run offline once the dependencies are
cached.

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
uv run --locked --only-dev prek run --all-files
```

## Add a rule

1. Reproduce the problem with a minimal input and find a valid counterexample.
   Check whether an existing tool can already make the decision.
2. Choose a stable code and slug. Define the rule with `rule!` in the closest
   module under `src/rules`. Add it in code order to `RULES` in
   `src/rules/mod.rs`. Keep file writes and command execution out of checks.
3. Write `docs/rules/CODE.md` and link it from the
   [rule families](usage.md#rule-families). The CLI embeds this page. Put each
   input in a fenced block under **Example** and the corrected file under
   **Correction**. Explain when edits need review.
   `cargo test --locked --test catalog` runs the examples and checks exact
   edits.
4. Test unrelated content, already-correct inputs and repeated fixes. Run the
   relevant module while iterating, for example
   `cargo test --locked --test cli package::`. Report a diagnostic alone if the
   intended repair is ambiguous.
5. Review the affected rules in `review.html` from the impact report. Add an
   entry under **New rules** in [the changelog](../CHANGELOG.md) using the
   existing format. Include the author and add the PR reference once assigned.
   Preserve rule codes across releases.

## Compare real repositories

The pinned corpus contains public MQT and MQSC projects. Fetching is separate
from analysis. Place the corpus outside your working tree. Start with an empty
directory you control. Rerun `--fetch` to resume interrupted downloads. Existing
checkouts stay untouched. No project code needs to run.

```sh
uv run scripts/impact.py ../checks-corpus --fetch
cargo build --release --locked
uv run --locked --only-dev scripts/review.py ../checks-corpus
```

`review.py` runs `impact.py` and adds the interactive review. The comparison
checks all registered rules in isolation and writes a JSON report and a patch
for each project in `target/impact`. It runs `git apply --check` on each
nonempty patch. Add `--baseline /path/to/previous/mqt-checks` to compare
diagnostics and proposed edits with another executable. When adding an input
type, update `INPUTS` in [the comparison script](../scripts/impact.py) and fetch
into a fresh directory. The script rejects a sparse checkout that omits a
required tracked file.

Open `target/impact/review.html` or the copy in the PR's `impact` artifact. It
works offline. Filter new or changed rules by repeated findings, affected
projects or a single repository. In **Corpus**, select a rule's count to inspect
the proposed edits for that project. Keep decisions and notes in the browser.
Use **Export feedback** to copy them into chat. When clipboard access or
downloads are blocked, copy the selected text manually. To continue in a new
review of the same version, paste the export under **Resume from export**.
Existing notes and decisions take precedence.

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

Set the version with `uv version --no-sync X.Y.Z`. The wheel, CLI and JSON
reports read it from `pyproject.toml`. Update the uvx pin in
`.pre-commit-hooks.yaml` and the examples in the README and usage guide. Date
the new [changelog](../CHANGELOG.md) section and update the version links there
and in the [upgrade guide](../UPGRADING.md).

Once the release changes land, verify the version on current `main` and dispatch
CD from that checkout.

```sh
gh workflow run cd.yml --ref main -f version="$(uv version --short)"
```

Verify the source distribution, five wheels and five native archives. A
maintainer then approves the `release` deployment. The shared MQT workflow
creates the GitHub release and tag, so leave the tag available. The `pypi` job
uses Trusted Publishing. After publication, review the automatic development
version bump PR.
