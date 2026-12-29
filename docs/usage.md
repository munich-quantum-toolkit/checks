# Using MQT Checks

Run commands from the project root. With no paths, `check` uses the current
directory. Explicit paths are repository-relative. Use `--` before filenames
that might start with a dash.

```sh
mqt-checks rule
mqt-checks rule NOX
mqt-checks rule NOX101
mqt-checks check --show-plan
mqt-checks check --statistics
mqt-checks check --select DOC102 --diff README.md
mqt-checks check --select DOC102 --fix README.md
```

Directory scans respect Git ignore files. Explicit Markdown, reStructuredText
and C++ file arguments bypass Git ignore patterns. Both respect configured
exclusions and skip build, environment and vendor directories. The `VENDOR`
checks inspect imported headers separately.

Use `--statistics` to see which rules account for the most findings. The table
on stdout separates errors and warnings and counts available safe fixes and
opt-in migrations. With `--fix` it counts what remains after rechecking. Skipped
inputs and changed files still go to stderr.

## Rule families

Use `--select` with the family prefix or follow a code to see an example and its
correction. `mqt-checks rule` lists each code, name and fix policy. Pass a
family such as `rule NOX` to narrow the index, a code to read one explanation,
or `rule --all` to read every explanation. With `--json`, each form returns an
array of matching rules with full explanations.

### BIND · Python bindings

For `mqt.nox.stubs`, [BIND101](rules/BIND101.md) checks that the build group
includes nanobind. [BIND102](rules/BIND102.md) checks the module list. The
dependency migration can update `pyproject.toml` when you pass `noxfile.py`.
Review the diff and run `uv lock` after applying it.

[BIND103](rules/BIND103.md) catches extensions competing for one output name.
[BIND104](rules/BIND104.md) checks for generated stubs under `python/`. Passing
a `.pyi` file there rechecks the layout. Only filenames are needed for this
check. [BIND105](rules/BIND105.md) reports repeated nanobind patterns in `.txt`
files under `bindings/` selected by a literal `--pattern-file` or `-p`. Review
the first replacement before removing unreachable blocks with
`--fix --allow-migration BIND105`. [BIND106](rules/BIND106.md) keeps stub
generation and formatting in the same directory. [BIND107](rules/BIND107.md)
checks those pattern file paths and can update a moved file after review.

### CI · MQT Workflows

[CI101](rules/CI101.md) checks that the MQT Python lint workflow can select a
root `ty` hook. [CI102](rules/CI102.md) requires MQT Workflows v3.1.2 or newer
in reusable jobs and action steps. [CI103](rules/CI103.md) checks that requests
for stub regeneration have a `stubs` session. Passing a hook configuration or
`noxfile.py` rechecks the corresponding requirement across workflows.

[CI104](rules/CI104.md) checks the format of ready and draft test session lists.
[CI105](rules/CI105.md) checks their names against `noxfile.py`, including the
defaults in MQT Workflows.

[CI106](rules/CI106.md) validates change detection inputs and fixes the case of
built-in names. [CI107](rules/CI107.md) follows job conditions back to the
additional filters they consume.

[CI108](rules/CI108.md) checks that a dedicated `alls-green` job has an explicit
condition. [CI109](rules/CI109.md) matches its exceptions to direct job IDs.
[CI110](rules/CI110.md) checks visible configure, build and test presets used by
the MQT C++ workflows against `CMakePresets.json`. [CI111](rules/CI111.md) and
[CI112](rules/CI112.md) check the changelog and upgrade guide linked from GitHub
releases. [CI113](rules/CI113.md) checks the builder paths used for
documentation publication. [CI114](rules/CI114.md) checks the builder's Nox
session. [CI115](rules/CI115.md) removes explicit C++ inputs that match the MQT
Workflows defaults. [CI116](rules/CI116.md) checks group and extra names in
workflow commands against the root Python project. [CI117](rules/CI117.md) makes
unconditional artifact uploads fail when their paths match no files.

### CMAKE · Native dependencies

[CMAKE101](rules/CMAKE101.md) checks that the default fetch in
`cmake/ExternalDependencies.cmake` meets its minimum version.
[CMAKE102](rules/CMAKE102.md) detects a stale version declaration. After
verifying the pin, opt in with `--fix --allow-migration CMAKE102`.
[CMAKE103](rules/CMAKE103.md) checks documented CMake and CTest commands against
their respective preset lists in `CMakePresets.json`.
[CMAKE104](rules/CMAKE104.md) compares source build instructions to the root
`cmake_minimum_required` declaration. [CMAKE105](rules/CMAKE105.md) requires
standard shared presets for local builds, tests, coverage and lint.
[CMAKE106](rules/CMAKE106.md) makes CTest fail on an empty test selection.
[CMAKE107](rules/CMAKE107.md) removes blanket retries that hide failures.

### CORE · MQT Core

[CORE101](rules/CORE101.md) compares MQT Core release lines used to build and
run native wheels. [CORE102](rules/CORE102.md) checks versioned Linux library
exclusions in cibuildwheel. Verify the provider wheel's filenames before opting
in with `--fix --allow-migration CORE102`. [CORE103](rules/CORE103.md) checks
whether CMake can discover the Core wheel declared in `build-system.requires`.
[CORE104](rules/CORE104.md) compares the automatic MLIR download with Core's
required SDK series. [CORE105](rules/CORE105.md) keeps the installation guide's
default version in sync with `cmake/InstallMLIR.cmake`.
[CORE106](rules/CORE106.md) checks the dev container's setup-mlir revision and
SDK version together. Review both pins before opting into the migration.

### CPP · C and C++

[CPP101](rules/CPP101.md) flags blanket clang-tidy suppressions and can convert
a colon followed by check names to a scoped list with `--fix`.
[CPP102](rules/CPP102.md) fixes whitespace before a named list and
[CPP103](rules/CPP103.md) keeps suppressions out of Doxygen.
[CPP104](rules/CPP104.md) detects parent-relative includes and
[CPP105](rules/CPP105.md) flags test framework headers in production code.
[CPP106](rules/CPP106.md) migrates standalone Doxygen blocks to `///`.
[CPP107](rules/CPP107.md) standardizes Doxygen command names.
[CPP108](rules/CPP108.md) removes redundant `@brief` commands from single-line
summaries. [CPP109](rules/CPP109.md) prefers GoogleTest comparisons that show
both operands on failure. These checks run without a compilation database. They
skip generated files marked in leading comments and dependency trees such as
`extern/` and `vendor/`. Add other generated and third-party paths to `exclude`.

### DOC · Documentation

[DOC101](rules/DOC101.md) requires the `PC170` waiver in Markdown projects that
configure repo-review. [DOC102](rules/DOC102.md) checks arXiv citations.
[DOC103](rules/DOC103.md) quotes extras in installation commands.
[DOC104](rules/DOC104.md) checks documented extras against
`project.optional-dependencies` when either file changes.
[DOC105](rules/DOC105.md) compares documented Python minimums to
`project.requires-python`. [DOC106](rules/DOC106.md) checks that a Read the Docs
badge shows the status of the linked project. [DOC107](rules/DOC107.md) checks
relative links and images in a root `README.md` used as the package description.
[DOC108](rules/DOC108.md) flags each reStructuredText page in `docs/` and
`doc/`. [DOC109](rules/DOC109.md) checks group and extra names in documented uv
and pip commands.

### LINT · Python lint policy

[LINT101](rules/LINT101.md) checks Ruff selectors and
[LINT102](rules/LINT102.md) checks ty severity defaults. Both require explicit
settings on projects declaring Python metadata or dependency groups. Review the
new diagnostics before enabling automatic fixes in the downstream tools.
[LINT103](rules/LINT103.md) enables Ruff formatting of code examples in
docstrings. [LINT104](rules/LINT104.md) removes preview flags that repeat the
global Ruff setting. [LINT105](rules/LINT105.md) points Ruff at the namespace
directory declared by the Python build.

### MLIR · Compiler development

[MLIR101](rules/MLIR101.md) identifies verification that immediately repeats the
default MLIR parser's work in C++ tests. Use `--select MLIR101 --diff` to review
the proposed removals before opting into the migration.
[MLIR102](rules/MLIR102.md) checks explicit `const` qualification of MLIR
handles and views. [MLIR103](rules/MLIR103.md) recommends `moduleOp` for
`ModuleOp` variables named `module` or `mod` and can rename simple parameters on
request. [MLIR104](rules/MLIR104.md) compares the MLIR and bindings clang-tidy
files when they explicitly declare a mirror. [MLIR105](rules/MLIR105.md) uses
LLVM's current presence-aware names for nullable casts and type checks.

### NOX · MQT Nox sessions

[NOX101](rules/NOX101.md) checks MQT Nox dependency groups. Passing either
`noxfile.py` or `pyproject.toml` checks both files. [NOX102](rules/NOX102.md)
requires a current `mqt-nox` dependency in inline script metadata.
[NOX103](rules/NOX103.md) fixes the spelling of explicit group references.
[NOX104](rules/NOX104.md) applies the same minimum in the development group and
compares its release line with the script. [NOX106](rules/NOX106.md) catches
single strings expanded into individual characters. [NOX107](rules/NOX107.md)
checks the groups and extras passed to `uv sync` through `install_args`. Python
is parsed without executing it.

[NOX108](rules/NOX108.md) checks that the test groups supply pytest-cov for MQT
Nox's coverage options. Review the dependency and run `uv lock` after applying
the migration.

[NOX109](rules/NOX109.md) checks explicit test interpreters against the minimum
Python version.

### PKG · Python packaging

[PKG101](rules/PKG101.md) checks references to dependency groups in
`pyproject.toml`. [PKG102](rules/PKG102.md) fixes equivalent spellings of groups
and extras. [PKG103](rules/PKG103.md) and [PKG104](rules/PKG104.md) check names
for invalid characters and collisions. [PKG105](rules/PKG105.md) detects cycles
in group includes. [PKG106](rules/PKG106.md) checks the extras selected by the
wheel tests and by the project's own optional dependencies.
[PKG107](rules/PKG107.md) checks Python version classifiers against
`requires-python`. [PKG108](rules/PKG108.md) compares the dev container's uv
image with the project minimum and the shared minimum in
[PKG110](rules/PKG110.md). The latter also checks the project's own uv
requirement. [PKG109](rules/PKG109.md) finds ignored Coverage.py settings and
can move them to their run or report table. [PKG111](rules/PKG111.md) raises the
minimum versions of development tools in dependency groups and applies the same
pytest minimum to direct test runs. [PKG112](rules/PKG112.md) flags deprecated
license classifiers and can remove them once the project declares a license
expression. [PKG113](rules/PKG113.md) finds broad coverage patterns that can
hide entire functions. [PKG114](rules/PKG114.md) checks that uv watches native
build inputs for editable scikit-build-core installs. [PKG115](rules/PKG115.md)
and [PKG116](rules/PKG116.md) add links to the project's documentation and
changelog in the package metadata. [PKG117](rules/PKG117.md) separates
persistent scikit-build-core directories by wheel tag and CMake build type.
[PKG118](rules/PKG118.md) resolves uv dependency groups in the package
cibuildwheel is building. [PKG119](rules/PKG119.md) uses its native test groups
in place of separate installation commands.

### PREK · Git hooks

[PREK101](rules/PREK101.md) looks for each hook called by `mqt.nox.stubs`.
[PREK102](rules/PREK102.md) checks whether explicit stage or type filters
prevent those hooks from processing generated stubs. [PREK103](rules/PREK103.md)
checks that Ruff fixes run before formatting when priorities are explicit.
[PREK105](rules/PREK105.md) checks the groups and extras passed to the ty hook.
[PREK106](rules/PREK106.md) catches filename arguments that prevent the project
check from running. [PREK107](rules/PREK107.md) requires a rumdl check hook with
MD052 shortcut references enabled. [PREK108](rules/PREK108.md) requires the
shared `validate-pyproject` hook to check Python metadata and Trove classifiers.
[PREK109](rules/PREK109.md) requires an explicit minimum prek version so
contributors running a global install get the same floor as the dev group.
[PREK110](rules/PREK110.md) checks that the standard merge conflict hook runs on
ordinary commits. [PREK111](rules/PREK111.md) opts the two standard whitespace
hooks into staging their own fixes with prek. [PREK112](rules/PREK112.md)
removes redundant Ruff hook settings.

### QDMI · Device discovery

[QDMI101](rules/QDMI101.md) checks module names in the provider entry points.
[QDMI102](rules/QDMI102.md) checks the scikit-build-core install directory and
[QDMI103](rules/QDMI103.md) detects overlapping searches. Verify discovery in
the installed wheel after changing entry points.

### QISKIT · Qiskit C API

[QISKIT101](rules/QISKIT101.md) migrates the C API includes to angle brackets
after review. The case-sensitive match preserves a local `"Qiskit.h"`.
[QISKIT105](rules/QISKIT105.md) checks that the C API declarations precede the
function table. In `MQT_QISKIT_VERSION` registrations in `.inc` files,
[QISKIT102](rules/QISKIT102.md) checks the header release against runtime
dispatch, [QISKIT103](rules/QISKIT103.md) flags repeated minor versions and
[QISKIT104](rules/QISKIT104.md) aligns the test minimum after review.

### REL · Release notes

[REL102](rules/REL102.md) sorts PR definitions by descending number and
[REL103](rules/REL103.md) labels contributor blocks and sorts definitions by
login. The visible credits stay in place. If [REL101](rules/REL101.md) finds a
PR number mismatch, the command reports it for review even after fixing other
issues in that file. [REL105](rules/REL105.md) requires bold contributor credits
and matching profile definitions. [REL106](rules/REL106.md) corrects
`/pulls/NUMBER` in GitHub PR links. If a correction enables sorting, the same
`--fix` or `--diff` includes both edits when both rules are selected.
[REL108](rules/REL108.md) can switch a single-tag comparison to the matching
GitHub release.

### REN · Renovate

[REN101](rules/REN101.md) checks annotated CMake pins against the shared MQT
preset. It can repair the comment syntax and remove intervening blank lines.
[REN102](rules/REN102.md) checks that the repository in each annotation agrees
with the GitHub URL in the corresponding CMake fetch declaration.

### REV · Repository policy and repo-review waivers

[REV101](rules/REV101.md) requires local Renovate configuration and the `GH200`
waiver in projects using repo-review. [REV102](rules/REV102.md) checks that a
waiver naming typos has a matching hook.

### VENDOR · SDK snapshots

Checks apply to `vendor/<component>/<version>/PROVENANCE.json` when the version
starts with a digit, including prereleases such as `0.16.0b3`.
[VENDOR101](rules/VENDOR101.md) checks the embedded version,
[VENDOR102](rules/VENDOR102.md) checks the license and header inventory, and
[VENDOR103](rules/VENDOR103.md) checks their digests. Selecting a header,
license or manifest checks that snapshot. All checks work offline and leave the
imported files unchanged.

## Configuration

By default, every rule runs as an error. New rules take effect when you upgrade.
A project with its own Nox conventions and archived citations could list its
exceptions in `pyproject.toml`.

```toml
[tool.mqt-checks]
ignore = ["NOX101"]
exclude = ["generated/**"]

[tool.mqt-checks.severity]
DOC102 = "warning"

[tool.mqt-checks.per-file-ignores]
"docs/archive/**" = ["DOC102"]
```

Alternatively, use `mqt-checks.toml` with the same keys at the top level.
Configure the tool in one file only. `select` limits the enabled rules and
`--select` replaces that selection for one run. A family such as `DOC` enables
all its members, including future additions. Use exact codes to adopt new checks
individually. `ignore` and `per-file-ignores` take precedence even with
`--select ALL`. Set severity per code to `warning` or `error`. Use `--isolated`
to ignore project configuration. Use `--strict` to fail on reported analysis
skips.

## Reviewing changes

Preview release note edits before applying them.

```sh
mqt-checks check --select REL --diff
mqt-checks check --select REL --fix
```

`--diff` previews all proposed edits, including migrations. `--fix` applies safe
edits for selected rules. To apply a migration, select its code and pass it to
`--allow-migration`, for example `--fix --allow-migration CMAKE102`. The checker
rechecks edits in memory before replacing files individually. It never stages
files.

## Automation

```sh
mqt-checks check --output-format json
mqt-checks rule --all --json
mqt-checks schema config
mqt-checks schema report
```

`--show-plan` lists selected rules and analysis inputs without running the
analyzers. JSON reports use schema version 1. Paths are relative to the project
root. Byte offsets start at zero and exclude the end. Lines and Unicode scalar
columns start at one. Use the byte ranges when applying edits.

Exit status 0 means no errors remain. Status 1 means that errors remain. Status
2 signals an invocation, configuration or execution problem, including
incomplete analysis in strict mode. Diagnostics go to stderr in text mode.

## Git hooks

Both prek and pre-commit can use the same hook. It requires uv on the PATH.

```yaml
minimum_prek_version: "0.6.0"

repos:
  - repo: https://github.com/munich-quantum-toolkit/checks
    rev: v0.0.3
    hooks:
      - id: mqt-checks
```

Keep the hook read-only while evaluating a rule. A change to a supporting file
can trigger edits in other files. Passing `mqt-checks.toml` rechecks the whole
project. Review and stage any fixes yourself. Run a full check in CI as well,
since file hooks can miss deletions. To test the hook before release, use the
[local wheel test](development.md#verify-the-package).
