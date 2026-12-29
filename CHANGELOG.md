<!-- Entries in each category are sorted by merge time, with the latest PRs appearing first. -->

# Changelog

All notable changes to this project will be documented in this file.

The format is based on a mixture of [Keep a Changelog] and [Common Changelog].
During the initial `0.0.x` series, patch releases may introduce new rules. Pin
the version and [review the changes](UPGRADING.md) before upgrading.

## [Unreleased]

### New rules

- **[CMAKE107]** · `ctest-retry-until-pass` · Opt-in migration\
  Remove automatic retries that let failed tests pass on a later attempt.
  ([#163]) ([**@burgholzer**])
- **[CMAKE106]** · `empty-ctest-suite` · Opt-in migration\
  Require CTest to fail when a test preset selects no tests. ([#162])
  ([**@burgholzer**])
- **[LINT105]** · `ruff-namespace-directory` · Opt-in migration\
  Point Ruff at the namespace directory used by the package build. ([#161])
  ([**@burgholzer**])
- **[PKG119]** · `wheel-test-group-install` · Opt-in migration\
  Declare wheel test dependencies with cibuildwheel's `test-groups`. ([#160])
  ([**@burgholzer**])
- **[PKG118]** · `implicit-wheel-build-project` · Opt-in migration\
  Resolve uv build groups in the package that cibuildwheel is building. ([#159])
  ([**@burgholzer**])
- **[MLIR105]** · `llvm-present-cast` · Opt-in migration\
  Replace LLVM's forwarding aliases for nullable casts and type checks with
  their presence-aware counterparts. ([#158]) ([**@burgholzer**])
- **[LINT104]** · `redundant-ruff-preview` · Opt-in migration\
  Let Ruff's global preview setting apply to the formatter and linter. ([#157])
  ([**@burgholzer**])
- **[PREK112]** · `redundant-ruff-hook-option` · Safe fix\
  Remove file type and serialization overrides that repeat the pinned Ruff hook
  manifest. ([#156]) ([**@burgholzer**])
- **[PKG117]** · `shared-native-build-directory` · Opt-in migration\
  Separate persistent CMake builds by wheel tag and build type. ([#153])
  ([**@burgholzer**])
- **[PKG115]** · `missing-documentation-url` · Opt-in migration\
  Link the project manual from the package index. ([#152]) ([**@burgholzer**])
- **[PKG116]** · `missing-changelog-url` · Opt-in migration\
  Link the root changelog from the package index. ([#152]) ([**@burgholzer**])
- **[CI117]** · `missing-artifact-error` · Opt-in migration\
  Fail unconditional GitHub Actions uploads if no files match. ([#151])
  ([**@burgholzer**])
- **[CPP109]** · `gtest-comparison` · Opt-in migration\
  Show both operands when a GoogleTest comparison fails. ([#150])
  ([**@burgholzer**])
- **[LINT103]** · `ruff-docstring-code-format` · Opt-in migration\
  Format Python examples in docstrings with Ruff. ([#149]) ([**@burgholzer**])
- **[PKG114]** · `native-build-cache` · Opt-in migration\
  Watch local changes to CMake files, headers and source files in editable
  scikit-build-core installs. ([#147]) ([**@burgholzer**])
- **[PKG113]** · `broad-coverage-exclusion` · Opt-in migration\
  Remove broad exclusions that can hide real code from Coverage.py. ([#146])
  ([**@burgholzer**])
- **[PREK111]** · `stage-whitespace-fixes` · Opt-in migration\
  Allow installed prek hooks to stage end-of-file and trailing-whitespace fixes
  automatically. ([#145]) ([**@burgholzer**])
- **[PREK110]** · `merge-conflict-markers` · Opt-in migration\
  Run the standard conflict marker hook on ordinary commits, including changes
  introduced by a patch. ([#144]) ([**@burgholzer**])
- **[PREK109]** · `minimum-prek-version` · Opt-in migration\
  Require prek 0.6.0 or newer in the active hook configuration as well as in
  development dependencies. ([#143]) ([**@burgholzer**])
- **[CPP108]** · `redundant-doxygen-brief` · Safe fix\
  Drop `@brief` from standalone `///` lines that already supply a Doxygen
  summary. ([#142]) ([**@burgholzer**])
- **[CPP107]** · `doxygen-command-spelling` · Safe fix\
  Use `@` for leading Doxygen commands in `///` comments and standardize
  `@return` and `@throws`. ([#141]) ([**@burgholzer**])
- **[CI116]** · `workflow-dependency-selector` · Opt-in migration\
  Check dependency groups and extras in workflow commands against the root
  Python project. ([#140]) ([**@burgholzer**])
- **[DOC109]** · `documented-dependency-selector` · Opt-in migration\
  Check the same selectors in documented uv and pip commands. ([#140])
  ([**@burgholzer**])
- **[PREK108]** · `validate-pyproject-hook` · Diagnostic only\
  Require the schema-store validator to check `pyproject.toml` at pre-commit,
  including Trove classifiers. ([#138]) ([**@burgholzer**])
- **[PKG112]** · `license-classifier` · Opt-in migration\
  Remove deprecated license classifiers when the project already declares a
  license expression. ([#137]) ([**@burgholzer**])
- **[PKG111]** · `development-tool-minimum` · Opt-in migration\
  Require recent development tools in dependency groups while preserving runtime
  and SDK requirements. ([#136]) ([**@burgholzer**])
- **[PKG110]** · `minimum-uv-version` · Opt-in migration\
  Require uv 0.13.17 or newer in Python projects and uv configurations. ([#133])
  ([**@burgholzer**])
- **[PREK107]** · `rumdl-reference-checks` · Opt-in migration\
  Require the rumdl check hook and enable shortcut reference checks in its
  configuration. ([#130]) ([**@burgholzer**])
- **[DOC108]** · `restructuredtext-page` · Diagnostic only\
  Flag every reStructuredText page in `docs/` and `doc/` so it can be converted
  to MyST Markdown. ([#128]) ([**@burgholzer**])
- **[CMAKE105]** · `standard-cmake-presets` · Diagnostic only\
  Require shared debug, release, coverage and lint presets for CMake projects.
  ([#127]) ([**@burgholzer**])

### Added

- Resume a review of the same version by pasting exported feedback. Keep any
  notes and decisions already entered on the new page. ([#194])
  ([**@burgholzer**])
- Highlight the exact source range and proposed edit in the offline rule review.
  Show related declarations alongside the finding. ([#193]) ([**@burgholzer**])
- Filter the offline rule review by repeated findings, affected projects or a
  single repository. Open a rule's findings from the project comparison.
  ([#166]) ([**@burgholzer**])
- Review rules, individual findings and proposed edits offline in `review.html`
  from the PR's `impact` artifact. Copy all feedback even when downloads are
  unavailable. ([#155]) ([**@burgholzer**])

### Changed

- [PKG111] applies the same pytest minimum to dependency groups and direct test
  runs in projects with pytest configuration. ([#164]) ([**@burgholzer**])
- Give each priority in a [PREK103] swap its own edit so removing a default
  between the hooks cannot interfere with reordering them. ([#156])
  ([**@burgholzer**])
- Check independent C++ files in parallel and look up MLIR handles directly in
  the syntax tree. Single-file checks stay on the calling thread. ([#154])
  ([**@burgholzer**])
- Recognize the standard project URL aliases in [DOC107] and withhold automatic
  README edits for conflicting repository links. ([#152]) ([**@burgholzer**])
- [PKG102] fixes the spelling of extras as well as groups. [NOX107] and
  [PREK105] use the same declarations, correct wrong flags and spellings in one
  edit, and check groups even when extras are dynamic. ([#139])
  ([**@burgholzer**])
- [NOX108] inserts `pytest-cov>=7.1` beside pytest, following included groups
  and literal installation flags. Both [NOX108] and [BIND101] now edit only the
  insertion point. ([#135]) ([**@burgholzer**])
- [NOX102] and [NOX104] require `mqt-nox` 1.1.0 or newer in inline metadata and
  the development group. Both can now raise old requirements. ([#134])
  ([**@burgholzer**])
- [PKG108] uses the higher of the shared and project uv minimums for the dev
  container. ([#133]) ([**@burgholzer**])
- [REL105] requires bold contributor credits and updates the matching GitHub
  profile definitions with them. ([#132]) ([**@burgholzer**])
- [REL103] labels contributor link sections as sorted alphabetically. `--fix`
  can add the marker even for the first contributor. ([#131])
  ([**@burgholzer**])
- [REV101] requires local Renovate configuration even without a waiver. Once
  configured, it can add a missing `GH200` waiver for repo-review. ([#129])
  ([**@burgholzer**])
- [DOC101] checks for the `PC170` waiver after the last reStructuredText page is
  gone and can add it on request. ([#128]) ([**@burgholzer**])
- Extend [CPP106] to Qt-style `/*!` documentation. Preserve the separation
  between summaries and details under the Doxygen settings used by MQT projects.
  ([#126]) ([**@burgholzer**])
- Recognize redundant verification after MLIR file and string parsing in
  [MLIR101], including literal verifying parser configurations, `.get()` and
  negative assertions on `failed`. ([#125]) ([**@burgholzer**])
- Flag `mod` alongside `module` on MLIR `ModuleOp` handles in [MLIR103]. The
  optional rename updates only the parameter's own uses. ([#124])
  ([**@burgholzer**])
- Apply redundant workflow input removals ([CI115]), scoped clang-tidy
  suppressions ([CPP101]), arXiv links ([DOC102]) and package README links
  ([DOC107]) with `--fix`. Only remove inputs on the verified MQT Workflows
  release. ([#122]) ([**@burgholzer**])

### Fixed

- Include root and nested `.ignore` files in corpus snapshots so offline reviews
  respect the same exclusions as a full checkout. ([#192]) ([**@burgholzer**])
- Keep [NOX101] skips attached to the dynamic argument. Moving a call no longer
  blocks an unrelated edit, and changing the skipped expression on the same line
  now stops the edit. ([#190]) ([**@burgholzer**])
- Make the [CMAKE106] and [CMAKE107] edits produce identical files in either
  approval order, including presets with extra space before a comma. ([#188])
  ([**@burgholzer**])
- Recognize a single optional `.git` suffix consistently across hook checks.
  This keeps `ty` and whitespace migrations off unrelated repositories and stops
  lookalikes from satisfying [PREK108]. ([#187]) ([**@burgholzer**])
- `--isolated` no longer parses unrelated `pyproject.toml` metadata for
  installation examples or dependency selectors in docs, workflows, Nox sessions
  and ty hooks. ([#184]) ([**@burgholzer**])
- `CI115` recognizes mixed-case workflow pins accepted by `CI102`. `CI117` keeps
  the original spelling of the artifact path key when adding the missing input.
  ([#183]) ([**@burgholzer**])
- `CI107` points to each repeated filter expression in a workflow condition.
  ([#182]) ([**@burgholzer**])
- `REL105` preserves links whose one-sided emphasis already resolves to a
  destination. ([#180]) ([**@burgholzer**])
- `CPP107` and `CPP108` ignore example markers inside C++ strings and ordinary
  comments so later Doxygen commands still get checked. ([#179])
  ([**@burgholzer**])
- Check single MQT Nox arguments before wrapping them in lists so explicit
  migrations and previews agree. `BIND106` handles stub output flags directly.
  ([#176]) ([**@burgholzer**])
- Show the related hook declaration in `prek.toml` and `pyproject.toml` for
  `CI101`, `PREK101` and `PREK102`. ([#175]) ([**@burgholzer**])
- Use the normalized `build` group in `CORE101` and `CORE102`. Skip wheel
  repairs when group names or direct Core requirements are ambiguous. ([#174])
  ([**@burgholzer**])
- Keep Ruff, ty and uv table insertions consistent when applying migrations
  separately, including before project metadata and in standalone Ruff files
  without a final newline. ([#173]) ([**@burgholzer**])
- Follow the MLIR installer include across line breaks and comments. Only parse
  the root CMake file when a selected guide needs its version, so unrelated
  checks can still run in `--strict` mode. ([#170]) ([**@burgholzer**])
- Keep package URLs and repo-review waivers in the same order whether their
  migrations run together or separately. ([#167]) ([**@burgholzer**])
- Fix the [PKG111] and [PREK109] preview commands in the upgrade guide and rule
  reference. Use `--select` with `--diff` to preview one migration. ([#165])
  ([**@burgholzer**])
- Recheck nested fixes from the inside out so a cast can be updated in the same
  run as an assertion or parameter rename. ([#158]) ([**@burgholzer**])
- Keep TOML settings in their own table when several fixes insert keys and a new
  table at the same position. ([#148]) ([**@burgholzer**])
- Follow the SDK version and installer pin into `cmake/InstallMLIR.cmake` when
  checking Core's MLIR release series ([CORE104]), installation guide
  ([CORE105]) and dev container ([CORE106]). Changes to either CMake file
  trigger all three checks. ([#123]) ([**@burgholzer**])

### Removed

- [NOX105] is redundant once every supported `mqt-nox` accepts test groups.
  ([#134]) ([**@burgholzer**])
- [PREK104] no longer checks the uv lock hook revision. Keep the hook current
  with Renovate. ([#133]) ([**@burgholzer**])
- Retire [REL104] and [REL107]. Use rumdl for unresolved Markdown references and
  verify dotted release headings separately. ([#130]) ([**@burgholzer**])

## [0.0.3] - 2026-12-28

_An unconfigured check now runs all 98 rules as errors. Read the
[upgrade guide](UPGRADING.md#003) before running `--fix`._

### New rules

- **[CI115]** · `redundant-cpp-workflow-input` · Opt-in migration\
  Inherit the MQT Workflows C++ defaults so compiler, runner and flag updates
  reach callers. ([#118]) ([**@burgholzer**])
- **[PKG109]** · `misplaced-coverage-options` · Opt-in migration\
  Detect ignored Coverage.py options and move them into the right run or report
  table. ([#117]) ([**@burgholzer**])
- **[DOC107]** · `relative-package-readme-link` · Opt-in migration\
  Check links and images in package READMEs and offer absolute GitHub URLs for
  relative paths that would resolve against PyPI. ([#115]) ([**@burgholzer**])
- **[DOC106]** · `readthedocs-badge-project` · Opt-in migration\
  Use the Read the Docs project slug in a linked Shields badge. ([#114])
  ([**@burgholzer**])
- **[REL107]** · `missing-release-reference` · Diagnostic only\
  Report release headings without link definitions in the changelog and upgrade
  guide. ([#107]) ([**@burgholzer**])
- **[REL108]** · `single-tag-comparison` · Opt-in migration\
  Link a version label to its GitHub release when a comparison specifies only
  its own tag. ([#107]) ([**@burgholzer**])
- **[PKG108]** · `devcontainer-uv-minimum` · Opt-in migration\
  Raise a stale uv image tag in the dev container to the project's required
  minimum. ([#103]) ([**@burgholzer**])

### Changed

- Recognize [CPP106] documentation blocks even without a space after the opener.
  Report Qt-style blocks and preserve separate summaries around slash dividers.
  ([#119]) ([**@burgholzer**])
- Require MQT Workflows v3.1.2 or newer in jobs and steps. [CI102] reports
  unverifiable revisions and offers an opt-in migration for outdated pins.
  ([#116]) ([**@burgholzer**])
- Require explicit Ruff and ty defaults on Python projects, including those
  using inherited Ruff settings. [LINT101] and [LINT102] can add missing
  sections. The Ruff migration replaces redundant lists and their comments with
  `ALL` while retaining selectors that can override broader ignores. ([#113])
  ([**@burgholzer**])
- Run all rules as errors by default. Use project configuration to narrow the
  selection or downgrade individual findings. See the
  [upgrade guide](UPGRADING.md#003). ([#111]) ([**@burgholzer**])
- Reduce [MLIR101] startup time by letting the C++ parser validate identifiers
  in candidate verification checks. ([#109]) ([**@burgholzer**])
- ⚡ Skip parsing C++ function bodies for [CPP104] and [CPP105] when all
  directives are in a simple file header and no other check needs the body.
  ([#106]) ([**@burgholzer**])
- [CPP106] now preserves a preceding `///<` member summary when converting the
  next block. It also recognizes `@name` groups and declarations with a trailing
  suppression. ([#105]) ([**@burgholzer**])

### Fixed

- Read C++ generation notices only in leading comments. Keep generated
  FlatBuffers headers and dependencies under `extern/` out of C++ checks.
  ([#119]) ([**@burgholzer**])
- Ignore links and commands inside Markdown image descriptions. This keeps
  citation, installation, preset and release checks focused on rendered links
  and code. ([#112]) ([**@burgholzer**])
- Apply build, environment and vendor directory exclusions to explicit hook
  paths. ([#111]) ([**@burgholzer**])
- Stop terminal highlights for whole-line edits such as [MLIR101] at the last
  line the fix changes. ([#108]) ([**@burgholzer**])

## [0.0.2] - 2026-12-28

_This release adds 89 rules. The [upgrade guide](UPGRADING.md#002) explains how
to enable all 91 rules and review the 12 safe fixes._

### New rules

- **[NOX109]** · `unsupported-test-python` · Opt-in migration\
  Compare MQT Nox test interpreters with the Python minimum and offer to remove
  unsupported versions from literal matrices. ([#85]) ([**@burgholzer**])
- **[NOX108]** · `missing-pytest-cov` · Opt-in migration\
  Check the groups selected by MQT Nox test sessions and offer to add pytest-cov
  for the helper's coverage options. ([#84]) ([**@burgholzer**])
- **[PKG107]** · `unsupported-python-classifier` · Opt-in migration\
  Remove stale Python versions from package classifiers and Nox matrices derived
  from them. ([#83]) ([**@burgholzer**])
- **[PREK105]** · `unknown-ty-selector` · Opt-in migration\
  Check the ty hook's groups and extras against project metadata and offer to
  correct swapped flags. ([#79]) ([**@burgholzer**])
- **[PREK106]** · `ty-pass-filenames` · Opt-in migration\
  Restore the ty hook's project-wide invocation when filenames are forwarded to
  `uv check`. ([#79]) ([**@burgholzer**])
- **[CMAKE104]** · `documented-cmake-minimum` · Opt-in migration\
  Warn when setup instructions recommend an older CMake than the root build
  accepts and offer to align the version. ([#78]) ([**@burgholzer**])
- **[DOC105]** · `documented-python-minimum` · Opt-in migration\
  Check documented Python minimums against the package metadata and update them
  on request. ([#78]) ([**@burgholzer**])
- **[CI113]** · `invalid-docs-workflows` · Diagnostic only\
  Report malformed builder lists and stale workflow paths that prevent
  documentation publication. ([#77]) ([**@burgholzer**])
- **[CI114]** · `missing-docs-session` · Diagnostic only\
  Check that the MQT documentation builder can select the `docs` Nox session.
  ([#77]) ([**@burgholzer**])
- **[CI111]** · `missing-release-changelog` · Diagnostic only\
  Catch broken changelog links in GitHub releases. ([#76]) ([**@burgholzer**])
- **[CI112]** · `release-upgrade-guide` · Opt-in migration\
  Check the upgrade guide link and offer to include an existing guide in release
  notes. ([#76]) ([**@burgholzer**])
- **[REN102]** · `cmake-repository-mismatch` · Opt-in migration\
  Compare the annotated GitHub repository with the one CMake fetches and align
  `depName` on request. ([#74]) ([**@burgholzer**])
- **[REN101]** · `unmatched-cmake-pin` · Opt-in migration\
  Report annotations the MQT Renovate preset would miss and repair spacing
  around supported CMake pins on request. ([#73]) ([**@burgholzer**])
- **[PKG106]** · `unknown-package-extra` · Diagnostic only\
  Catch undeclared extras requested by cibuildwheel or another extra in the same
  distribution. ([#72]) ([**@burgholzer**])
- **[PREK104]** · `outdated-uv-lock-hook` · Opt-in migration\
  Check the uv version in the lock hook against the project minimum and raise
  outdated tags on request. ([#70]) ([**@burgholzer**])
- **[NOX107]** · `unknown-sync-selector` · Opt-in migration\
  Check group and extra names in MQT Nox install arguments. Switch the flag on
  request when the name belongs to the other table. ([#68]) ([**@burgholzer**])
- **[CMAKE103]** · `unknown-documented-preset` · Opt-in migration\
  Check documented configure, build and test commands and repair unambiguous
  preset spelling on request. ([#67]) ([**@burgholzer**])
- **[CI110]** · `missing-cmake-preset` · Opt-in migration\
  Check MQT C++ workflow presets for every required stage and correct
  unambiguous case differences on request. ([#65]) ([**@burgholzer**])
- **[QISKIT105]** · `qiskit-function-table-order` · Opt-in migration\
  Keep the Qiskit API header before its function table and swap adjacent
  directives on request. ([#63]) ([**@burgholzer**])
- **[DOC103]** · `unquoted-install-extra` · Safe fix\
  Quote literal extras in Markdown installation commands to prevent shell
  expansion. ([#61]) ([**@burgholzer**])
- **[DOC104]** · `unknown-install-extra` · Diagnostic only\
  Check documented extras against the project's optional dependencies. ([#61])
  ([**@burgholzer**])
- **[BIND107]** · `missing-stub-pattern-file` · Opt-in migration\
  Reconnect a moved nanobind pattern file to its stub session when the name has
  one match. ([#59]) ([**@burgholzer**])
- **[PREK103]** · `ruff-hook-order` · Opt-in migration\
  Run Ruff fixes before formatting by exchanging reversed prek priorities.
  ([#57]) ([**@burgholzer**])
- **[PREK101]** · `missing-stub-hook` · Diagnostic only\
  Check that the hooks called by `mqt.nox.stubs` exist. ([#56])
  ([**@burgholzer**])
- **[PREK102]** · `filtered-stub-hook` · Diagnostic only\
  Flag hook filters that skip generated `.pyi` files. ([#56])
  ([**@burgholzer**])
- **[LINT101]** · `ruff-select-all` · Opt-in migration\
  Include `ALL` in Ruff lint selectors while retaining explicit selections and
  ignores. ([#55]) ([**@burgholzer**])
- **[LINT102]** · `ty-all-errors` · Opt-in migration\
  Enable all ty rules as errors while preserving individual overrides. ([#55])
  ([**@burgholzer**])
- **[BIND106]** · `stubgen-output-option` · Opt-in migration\
  Move a stub generator directory override to `mqt.nox.stubs` and flag
  incompatible single-file output. ([#54]) ([**@burgholzer**])
- **[NOX106]** · `string-session-argument` · Opt-in migration\
  Wrap a single MQT Nox argument to prevent character-by-character expansion.
  ([#53]) ([**@burgholzer**])
- **[QISKIT102]** · `adapter-header-version` · Diagnostic only\
  Check the vendored Qiskit release against the C++ dispatch minimum. ([#50])
  ([**@burgholzer**])
- **[QISKIT103]** · `duplicate-adapter-minor` · Diagnostic only\
  Flag two registrations sharing the same Qiskit translation unit. ([#50])
  ([**@burgholzer**])
- **[QISKIT104]** · `adapter-test-minimum` · Opt-in migration\
  Align the Python test minimum with an unambiguous Qiskit adapter release.
  ([#50]) ([**@burgholzer**])
- **[BIND105]** · `shadowed-stub-pattern` · Opt-in migration\
  Remove unreachable repeated nanobind queries after checking which replacement
  to keep. ([#49]) ([**@burgholzer**])
- **[VENDOR101]** · `snapshot-version` · Diagnostic only\
  Check the embedded version of a vendored SDK against its directory. ([#48])
  ([**@burgholzer**])
- **[VENDOR102]** · `snapshot-files` · Diagnostic only\
  Report missing or unrecorded headers and licenses in SDK snapshots. ([#48])
  ([**@burgholzer**])
- **[VENDOR103]** · `snapshot-digest` · Diagnostic only\
  Verify recorded SHA-256 digests of vendored headers and licenses offline.
  ([#48]) ([**@burgholzer**])
- **[REL106]** · `invalid-pr-path` · Safe fix\
  Correct `/pulls/NUMBER` in GitHub PR definitions and report missing repository
  names. ([#46]) ([**@burgholzer**])
- **[REL104]** · `missing-pr-reference` · Diagnostic only\
  Report each unresolved PR reference in release notes. ([#45])
  ([**@burgholzer**])
- **[REL105]** · `missing-contributor-reference` · Safe fix\
  Match a broken contributor reference to an existing profile definition for the
  same login. ([#45]) ([**@burgholzer**])
- **[CORE106]** · `devcontainer-mlir-sdk` · Opt-in migration\
  Align the dev container's setup-mlir archive and SDK version with the CMake
  defaults in one migration. ([#43]) ([**@burgholzer**])
- **[CORE104]** · `mlir-sdk-series` · Diagnostic only\
  Report a default LLVM/MLIR download outside the required release series.
  ([#42]) ([**@burgholzer**])
- **[CORE105]** · `documented-mlir-sdk` · Safe fix\
  Update the installation guide's MLIR SDK default from the CMake cache
  declaration. ([#42]) ([**@burgholzer**])
- **[MLIR104]** · `clang-tidy-mirror` · Diagnostic only\
  Report a missing or divergent MLIR clang-tidy file when the policy declares an
  identical mirror. ([#41]) ([**@burgholzer**])
- **[CPP106]** · `block-doc-comment` · Opt-in migration\
  Convert standalone Doxygen blocks to `///` while keeping the documentation
  commands and skipping continued macros. ([#38]) ([**@burgholzer**])
- **[CORE103]** · `incompatible-core-discovery` · Opt-in migration\
  Catch a CMake package request that rejects the build's Core wheel. Offer to
  raise a stale request when the wheel and source pins agree. ([#37])
  ([**@burgholzer**])
- **[NOX104]** · `incompatible-mqt-nox-lines` · Opt-in migration\
  Compare script and development requirements for `mqt-nox` and offer to update
  an older compatible-release constraint in the dev group. ([#36])
  ([**@burgholzer**])
- **[NOX105]** · `unsupported-test-groups` · Diagnostic only\
  Flag calls to `mqt.nox.tests` with `groups` when the script requires `mqt-nox`
  1.0. ([#36]) ([**@burgholzer**])
- **[PKG103]** · `invalid-group-name` · Diagnostic only\
  Report invalid dependency group names at their declarations. ([#35])
  ([**@burgholzer**])
- **[PKG104]** · `duplicate-dependency-group` · Diagnostic only\
  Link dependency group declarations that collide after normalization. ([#35])
  ([**@burgholzer**])
- **[PKG105]** · `cyclic-group-include` · Diagnostic only\
  Trace circular `include-group` references to the closing include. ([#35])
  ([**@burgholzer**])
- **[MLIR102]** · `const-mlir-handle` · Opt-in migration\
  Check explicit MLIR handles and views for `const` and offer to update
  initialized local copies. ([#32]) ([**@burgholzer**])
- **[MLIR103]** · `module-handle-name` · Opt-in migration\
  Recommend `moduleOp` for MLIR module handles named `module`. ([#32])
  ([**@burgholzer**])
- **[CI108]** · `implicit-success-gate` · Opt-in migration\
  Let a dedicated aggregate job evaluate failed and skipped dependencies.
  ([#31]) ([**@burgholzer**])
- **[CI109]** · `unknown-gate-job` · Diagnostic only\
  Flag stale exceptions in `alls-green` skip and failure lists. ([#31])
  ([**@burgholzer**])
- **[BIND103]** · `stub-output-collision` · Diagnostic only\
  Detect extensions that would write stubs under the same name in one generation
  step. ([#30]) ([**@burgholzer**])
- **[BIND104]** · `missing-extension-stub` · Diagnostic only\
  Warn about missing flat or recursive stubs in the default MQT Nox output
  directory. ([#30]) ([**@burgholzer**])
- **[CI106]** · `invalid-change-filters` · Safe fix\
  Validate change detection inputs and correct capitalization of built-in filter
  names. ([#29]) ([**@burgholzer**])
- **[CI107]** · `unknown-change-filter` · Diagnostic only\
  Report job conditions that check for undeclared additional filters. ([#29])
  ([**@burgholzer**])
- **[CPP104]** · `parent-relative-include` · Diagnostic only\
  Report literal includes that traverse parent directories. ([#27])
  ([**@burgholzer**])
- **[CPP105]** · `test-framework-include` · Diagnostic only\
  Keep GoogleTest and GoogleMock headers out of production targets. ([#27])
  ([**@burgholzer**])
- **[QISKIT101]** · `quoted-qiskit-c-header` · Opt-in migration\
  Use angle brackets for the Qiskit C API umbrella header and Python extension
  table while preserving local headers. ([#27]) ([**@burgholzer**])
- **[QDMI101]** · `invalid-manifest-anchor` · Opt-in migration\
  Check module names used for QDMI discovery and convert a package path
  confirmed by the wheel layout. ([#25]) ([**@burgholzer**])
- **[QDMI102]** · `disjoint-manifest-directory` · Diagnostic only\
  Warn when the wheel install directory and the advertised QDMI package are in
  separate trees. ([#25]) ([**@burgholzer**])
- **[QDMI103]** · `overlapping-manifest-anchors` · Diagnostic only\
  Warn about duplicate or nested QDMI entry points that can register a manifest
  twice. ([#25]) ([**@burgholzer**])
- **[CI104]** · `invalid-nox-session-list` · Opt-in migration\
  Check both session list inputs to the Python test workflow and wrap a single
  bare session name in a JSON array. ([#23]) ([**@burgholzer**])
- **[CI105]** · `missing-test-session` · Diagnostic only\
  Check the session names requested for draft and ready PRs against
  `noxfile.py`, including workflow defaults. ([#23]) ([**@burgholzer**])
- **[REV101]** · `missing-renovate-config` · Diagnostic only\
  Warn when a repo-review waiver names Renovate but the project has no local
  configuration. ([#20]) ([**@burgholzer**])
- **[REV102]** · `missing-typos-hook` · Diagnostic only\
  Warn when a repo-review waiver names typos but no root hook has that ID or
  alias. ([#20]) ([**@burgholzer**])
- **[BIND101]** · `missing-nanobind` · Opt-in migration\
  Supply the stub generator through the build group using the declared nanobind
  requirement. ([#19]) ([**@burgholzer**])
- **[BIND102]** · `stubs-module-list` · Safe fix\
  Report missing module names and wrap a bare import name in a list for
  `mqt.nox.stubs`. ([#19]) ([**@burgholzer**])
- **[CORE101]** · `incompatible-core-requirements` · Diagnostic only\
  Report conflicting MQT Core release lines in native build and runtime
  requirements or the build group. ([#18]) ([**@burgholzer**])
- **[CORE102]** · `stale-core-exclusion` · Opt-in migration\
  Align versioned auditwheel exclusions with the Core 3.x libraries supplied at
  runtime. ([#18]) ([**@burgholzer**])
- **[MLIR101]** · `redundant-parse-verification` · Opt-in migration\
  Remove immediate repeat verification of successfully parsed MLIR modules in
  C++ tests. ([#17]) ([**@burgholzer**])
- **[CPP101]** · `unscoped-nolint` · Opt-in migration\
  Flag blanket clang-tidy suppressions without guessing the intended check.
  ([#16]) ([**@burgholzer**])
- **[CPP102]** · `spaced-nolint` · Safe fix\
  Remove the gap that makes clang-tidy ignore a named check list. ([#16])
  ([**@burgholzer**])
- **[CPP103]** · `nolint-doc-comment` · Safe fix\
  Keep leading clang-tidy directives out of Doxygen documentation. ([#16])
  ([**@burgholzer**])
- **[CMAKE101]** · `fetch-below-minimum` · Diagnostic only\
  Report a CMake dependency whose default fetch falls below its declared
  minimum. ([#15]) ([**@burgholzer**])
- **[CMAKE102]** · `stale-fetch-version` · Opt-in migration\
  Align a separate version declaration with the fetched release after review.
  ([#15]) ([**@burgholzer**])
- **[NOX103]** · `nox-group-spelling` · Safe fix\
  Align literal Nox group names with their unique declarations in
  `pyproject.toml`. ([#14]) ([**@burgholzer**])
- **[NOX102]** · `missing-mqt-nox-dependency` · Diagnostic only\
  Report Nox scripts that import `mqt.nox` without declaring `mqt-nox` in their
  inline dependencies. ([#13]) ([**@burgholzer**])
- **[DOC101]** · `rst-review-waiver` · Diagnostic only\
  Warn when a project waives repo-review's `PC170` check and still has
  reStructuredText pages under `docs/` or `doc/`. ([#12]) ([**@burgholzer**])
- **[CI103]** · `missing-stubs-session` · Diagnostic only\
  Report Python lint jobs that request stub regeneration without a matching Nox
  session. ([#11]) ([**@burgholzer**])
- **[PKG101]** · `unknown-package-group` · Diagnostic only\
  Report undeclared dependency groups in package includes, uv defaults and
  cibuildwheel test configurations. ([#10]) ([**@burgholzer**])
- **[PKG102]** · `group-reference-spelling` · Safe fix\
  Match a reference to the unique spelling in `[dependency-groups]` without
  changing which group it selects. ([#10]) ([**@burgholzer**])
- **[REL101]** · `mismatched-pr-link` · Diagnostic only\
  Flag PR labels that disagree with the linked GitHub pull request. ([#9])
  ([**@burgholzer**])
- **[REL102]** · `pr-link-order` · Safe fix\
  Sort PR link definitions by descending number. ([#9]) ([**@burgholzer**])
- **[REL103]** · `contributor-link-order` · Safe fix\
  Sort contributor definitions by GitHub login without changing visible credits.
  ([#9]) ([**@burgholzer**])
- **[CI102]** · `outdated-mqt-workflows` · Diagnostic only\
  Report calls to reusable MQT workflows older than v3.1.0, the first release
  that enables `ty` by default. ([#7]) ([**@burgholzer**])
- **[CI101]** · `missing-ty-hook` · Diagnostic only\
  Report MQT Python lint jobs that request a missing `ty` hook. Changes to
  either the workflow or the root hook configuration trigger the check. ([#7])
  ([**@burgholzer**])

### Added

- ✨ See errors, warnings and available edits per rule with
  `mqt-checks check --statistics`. ([#52]) ([**@burgholzer**])
- ✨ Browse rule names, defaults and fix policies with `mqt-checks rule`. Pass a
  family such as `rule MLIR` to filter the list. ([#33]) ([**@burgholzer**])
- ✨ Select every rule with `select = ["ALL"]` or `--select ALL`. Repository and
  per-file ignores still apply. ([#7]) ([**@burgholzer**])

### Changed

- ⚡ Reuse parsed TOML across rules in each analysis pass and include the
  filename in project metadata errors. ([#94]) ([**@burgholzer**])
- ⚡ Render only the lines covered by a diagnostic, reducing the cost of
  reporting many findings in one file. ([#88]) ([**@burgholzer**])
- [CI105] checks versioned session names against literal Nox interpreter lists,
  including shared matrices. ([#86]) ([**@burgholzer**])
- [CI101] reports hooks that let the Python lint workflow pass without running
  ty. [CI101] and [PREK102] now account for local hook stage defaults. ([#82])
  ([**@burgholzer**])
- ⚡ Skip parsing C++ code after the last candidate suppression when only
  comment checks apply. Skip an already ordered Qiskit header pair before
  parsing. ([#81]) ([**@burgholzer**])
- [CPP101] can recover the intended scope of a clang-tidy suppression when check
  names follow a colon. ([#80]) ([**@burgholzer**])
- [CPP106] can migrate short descriptions and wrapped documentation without
  promoting the text to a one-line summary. ([#75]) ([**@burgholzer**])
- [MLIR103] can rename a `ModuleOp` parameter and its direct uses in a function
  or lambda with `--fix --allow-migration MLIR103`. ([#71]) ([**@burgholzer**])
- [PKG101] and [PKG102] check dependency groups in direct `uv pip install`
  commands in cibuildwheel's `before-build` and `before-test` hooks. Equivalent
  spellings can be fixed automatically. ([#69]) ([**@burgholzer**])
- [DOC104] also checks installation examples in the root `AGENTS.md` against the
  project's optional dependencies. ([#67]) ([**@burgholzer**])
- ⚡ Skip parsing C++ files for [MLIR101] when the assertion follows a builder
  or conversion without a parser context. ([#64]) ([**@burgholzer**])
- ⚡ Build each batch of edits in source order. When a recheck blocks an edit,
  the error identifies the affected rule and location. ([#60])
  ([**@burgholzer**])
- ⚡ Reuse source positions for C++, Markdown and stub patterns so large batches
  of diagnostics avoid repeated full-file scans. ([#58]) ([**@burgholzer**])
- Migration hints name deletions and direct long or multiline edits to `--diff`.
  If skipped inputs prevent a patch, `--strict --diff` now shows all findings.
  ([#44]) ([**@burgholzer**])
- ⚡ Skip parsing C++ code after the last possible [CPP106] documentation block
  when no other selected rule needs the syntax tree. ([#39]) ([**@burgholzer**])
- [CI104] now avoids editing inputs shared through a YAML anchor on a job or its
  input mapping. ([#29]) ([**@burgholzer**])
- ⚡ Skip parsing C++ files when [CPP101], [CPP102] and [CPP103] only encounter
  ordinary scoped suppressions. ([#28]) ([**@burgholzer**])
- [BIND102] now accepts Unicode identifiers in module names and leaves
  non-identifiers unchanged. ([#25]) ([**@burgholzer**])
- ✨ Extend [NOX101] to the minimums, Qiskit, docs and stubs sessions and
  `mqt.nox.utils.install`. ([#14]) ([**@burgholzer**])

### Fixed

- [QISKIT101] and [QISKIT105] handle trailing spaces and missing final newlines.
  Both leave includes hidden by line continuations and incomplete branches for
  manual review. ([#101]) ([**@burgholzer**])
- Use the declared group name in [NOX108] so [NOX103] can fix a spelling without
  changing the coverage warning. ([#100]) ([**@burgholzer**])
- Quote filenames with control characters in `--diff` so Git applies each patch
  to the intended file. ([#99]) ([**@burgholzer**])
- `--diff` and `--show-plan` reject `--allow-migration`. [NOX107] and [PREK105]
  no longer suggest `--group dev` when `--no-dev` would prevent installation.
  ([#93]) ([**@burgholzer**])
- [CI104] flags null session lists. [CI105] matches literal Nox interpreter
  names exactly, including PyPy and free-threaded builds, and distinguishes a
  session without an interpreter from an empty matrix. ([#92])
  ([**@burgholzer**])
- [MLIR102] and [MLIR103] respect local and class aliases that hide MLIR
  handles, including in out-of-line methods. Both checks reuse name lookup
  results within each scope. ([#91]) ([**@burgholzer**])
- Passing `mqt-checks.toml` to the hook now rechecks all selected files.
  Workflow and Nox checks respect exclusions on supporting inputs. JSON reports
  omit a missing `pyproject.toml`. ([#90]) ([**@burgholzer**])
- Apply ancestor ignore files when checking a subdirectory and share traversal
  across overlapping directory arguments. Explicit file arguments still work.
  ([#62]) ([**@burgholzer**])
- Preserve command exit codes when a pipe closes early. Stream JSON reports
  without building a second copy in memory. ([#51]) ([**@burgholzer**])
- Prepare all `--fix` replacements before changing any files. A read-only
  destination now leaves earlier files untouched. ([#47]) ([**@burgholzer**])

## [0.0.1]

_For first-time setup, see [`UPGRADING.md`](UPGRADING.md#001)._

### New rules

- **[NOX101]** · `missing-dependency-group` · Diagnostic only\
  Report missing dependency groups in MQT Nox test sessions. The diagnostic
  points to both the request and the project's group declarations. ([#5])
  ([**@burgholzer**])
- **[DOC102]** · `arxiv-abstract` · Opt-in migration\
  Preview and apply the migration from arXiv PDF links to abstract pages. ([#5])
  ([**@burgholzer**])

### Added

- 📦 Run MQT Checks with uvx, prek, pre-commit or a native executable on Linux
  and Windows (x86-64 and ARM64) and macOS (Apple silicon). ([#5])
  ([**@burgholzer**])

<!-- Version links -->

[Unreleased]: https://github.com/munich-quantum-toolkit/checks/compare/v0.0.3...HEAD
[0.0.3]: https://github.com/munich-quantum-toolkit/checks/compare/v0.0.2...v0.0.3
[0.0.2]: https://github.com/munich-quantum-toolkit/checks/compare/v0.0.1...v0.0.2
[0.0.1]: https://github.com/munich-quantum-toolkit/checks/releases/tag/v0.0.1

<!-- PR links (sorted by PR number in descending order) -->

[#194]: https://github.com/munich-quantum-toolkit/checks/pull/194
[#193]: https://github.com/munich-quantum-toolkit/checks/pull/193
[#192]: https://github.com/munich-quantum-toolkit/checks/pull/192
[#190]: https://github.com/munich-quantum-toolkit/checks/pull/190
[#188]: https://github.com/munich-quantum-toolkit/checks/pull/188
[#187]: https://github.com/munich-quantum-toolkit/checks/pull/187
[#184]: https://github.com/munich-quantum-toolkit/checks/pull/184
[#183]: https://github.com/munich-quantum-toolkit/checks/pull/183
[#182]: https://github.com/munich-quantum-toolkit/checks/pull/182
[#180]: https://github.com/munich-quantum-toolkit/checks/pull/180
[#179]: https://github.com/munich-quantum-toolkit/checks/pull/179
[#176]: https://github.com/munich-quantum-toolkit/checks/pull/176
[#175]: https://github.com/munich-quantum-toolkit/checks/pull/175
[#174]: https://github.com/munich-quantum-toolkit/checks/pull/174
[#173]: https://github.com/munich-quantum-toolkit/checks/pull/173
[#170]: https://github.com/munich-quantum-toolkit/checks/pull/170
[#167]: https://github.com/munich-quantum-toolkit/checks/pull/167
[#166]: https://github.com/munich-quantum-toolkit/checks/pull/166
[#165]: https://github.com/munich-quantum-toolkit/checks/pull/165
[#164]: https://github.com/munich-quantum-toolkit/checks/pull/164
[#163]: https://github.com/munich-quantum-toolkit/checks/pull/163
[#162]: https://github.com/munich-quantum-toolkit/checks/pull/162
[#161]: https://github.com/munich-quantum-toolkit/checks/pull/161
[#160]: https://github.com/munich-quantum-toolkit/checks/pull/160
[#159]: https://github.com/munich-quantum-toolkit/checks/pull/159
[#158]: https://github.com/munich-quantum-toolkit/checks/pull/158
[#157]: https://github.com/munich-quantum-toolkit/checks/pull/157
[#156]: https://github.com/munich-quantum-toolkit/checks/pull/156
[#155]: https://github.com/munich-quantum-toolkit/checks/pull/155
[#154]: https://github.com/munich-quantum-toolkit/checks/pull/154
[#153]: https://github.com/munich-quantum-toolkit/checks/pull/153
[#152]: https://github.com/munich-quantum-toolkit/checks/pull/152
[#151]: https://github.com/munich-quantum-toolkit/checks/pull/151
[#150]: https://github.com/munich-quantum-toolkit/checks/pull/150
[#149]: https://github.com/munich-quantum-toolkit/checks/pull/149
[#148]: https://github.com/munich-quantum-toolkit/checks/pull/148
[#147]: https://github.com/munich-quantum-toolkit/checks/pull/147
[#146]: https://github.com/munich-quantum-toolkit/checks/pull/146
[#145]: https://github.com/munich-quantum-toolkit/checks/pull/145
[#144]: https://github.com/munich-quantum-toolkit/checks/pull/144
[#143]: https://github.com/munich-quantum-toolkit/checks/pull/143
[#142]: https://github.com/munich-quantum-toolkit/checks/pull/142
[#141]: https://github.com/munich-quantum-toolkit/checks/pull/141
[#140]: https://github.com/munich-quantum-toolkit/checks/pull/140
[#139]: https://github.com/munich-quantum-toolkit/checks/pull/139
[#138]: https://github.com/munich-quantum-toolkit/checks/pull/138
[#137]: https://github.com/munich-quantum-toolkit/checks/pull/137
[#136]: https://github.com/munich-quantum-toolkit/checks/pull/136
[#135]: https://github.com/munich-quantum-toolkit/checks/pull/135
[#134]: https://github.com/munich-quantum-toolkit/checks/pull/134
[#133]: https://github.com/munich-quantum-toolkit/checks/pull/133
[#132]: https://github.com/munich-quantum-toolkit/checks/pull/132
[#131]: https://github.com/munich-quantum-toolkit/checks/pull/131
[#130]: https://github.com/munich-quantum-toolkit/checks/pull/130
[#129]: https://github.com/munich-quantum-toolkit/checks/pull/129
[#128]: https://github.com/munich-quantum-toolkit/checks/pull/128
[#127]: https://github.com/munich-quantum-toolkit/checks/pull/127
[#126]: https://github.com/munich-quantum-toolkit/checks/pull/126
[#125]: https://github.com/munich-quantum-toolkit/checks/pull/125
[#124]: https://github.com/munich-quantum-toolkit/checks/pull/124
[#123]: https://github.com/munich-quantum-toolkit/checks/pull/123
[#122]: https://github.com/munich-quantum-toolkit/checks/pull/122
[#119]: https://github.com/munich-quantum-toolkit/checks/pull/119
[#118]: https://github.com/munich-quantum-toolkit/checks/pull/118
[#117]: https://github.com/munich-quantum-toolkit/checks/pull/117
[#116]: https://github.com/munich-quantum-toolkit/checks/pull/116
[#115]: https://github.com/munich-quantum-toolkit/checks/pull/115
[#114]: https://github.com/munich-quantum-toolkit/checks/pull/114
[#113]: https://github.com/munich-quantum-toolkit/checks/pull/113
[#112]: https://github.com/munich-quantum-toolkit/checks/pull/112
[#111]: https://github.com/munich-quantum-toolkit/checks/pull/111
[#109]: https://github.com/munich-quantum-toolkit/checks/pull/109
[#108]: https://github.com/munich-quantum-toolkit/checks/pull/108
[#107]: https://github.com/munich-quantum-toolkit/checks/pull/107
[#106]: https://github.com/munich-quantum-toolkit/checks/pull/106
[#105]: https://github.com/munich-quantum-toolkit/checks/pull/105
[#103]: https://github.com/munich-quantum-toolkit/checks/pull/103
[#101]: https://github.com/munich-quantum-toolkit/checks/pull/101
[#100]: https://github.com/munich-quantum-toolkit/checks/pull/100
[#99]: https://github.com/munich-quantum-toolkit/checks/pull/99
[#94]: https://github.com/munich-quantum-toolkit/checks/pull/94
[#93]: https://github.com/munich-quantum-toolkit/checks/pull/93
[#92]: https://github.com/munich-quantum-toolkit/checks/pull/92
[#91]: https://github.com/munich-quantum-toolkit/checks/pull/91
[#90]: https://github.com/munich-quantum-toolkit/checks/pull/90
[#88]: https://github.com/munich-quantum-toolkit/checks/pull/88
[#86]: https://github.com/munich-quantum-toolkit/checks/pull/86
[#85]: https://github.com/munich-quantum-toolkit/checks/pull/85
[#84]: https://github.com/munich-quantum-toolkit/checks/pull/84
[#83]: https://github.com/munich-quantum-toolkit/checks/pull/83
[#82]: https://github.com/munich-quantum-toolkit/checks/pull/82
[#81]: https://github.com/munich-quantum-toolkit/checks/pull/81
[#80]: https://github.com/munich-quantum-toolkit/checks/pull/80
[#79]: https://github.com/munich-quantum-toolkit/checks/pull/79
[#78]: https://github.com/munich-quantum-toolkit/checks/pull/78
[#77]: https://github.com/munich-quantum-toolkit/checks/pull/77
[#76]: https://github.com/munich-quantum-toolkit/checks/pull/76
[#75]: https://github.com/munich-quantum-toolkit/checks/pull/75
[#74]: https://github.com/munich-quantum-toolkit/checks/pull/74
[#73]: https://github.com/munich-quantum-toolkit/checks/pull/73
[#72]: https://github.com/munich-quantum-toolkit/checks/pull/72
[#71]: https://github.com/munich-quantum-toolkit/checks/pull/71
[#70]: https://github.com/munich-quantum-toolkit/checks/pull/70
[#69]: https://github.com/munich-quantum-toolkit/checks/pull/69
[#68]: https://github.com/munich-quantum-toolkit/checks/pull/68
[#67]: https://github.com/munich-quantum-toolkit/checks/pull/67
[#65]: https://github.com/munich-quantum-toolkit/checks/pull/65
[#64]: https://github.com/munich-quantum-toolkit/checks/pull/64
[#63]: https://github.com/munich-quantum-toolkit/checks/pull/63
[#62]: https://github.com/munich-quantum-toolkit/checks/pull/62
[#61]: https://github.com/munich-quantum-toolkit/checks/pull/61
[#60]: https://github.com/munich-quantum-toolkit/checks/pull/60
[#59]: https://github.com/munich-quantum-toolkit/checks/pull/59
[#58]: https://github.com/munich-quantum-toolkit/checks/pull/58
[#57]: https://github.com/munich-quantum-toolkit/checks/pull/57
[#56]: https://github.com/munich-quantum-toolkit/checks/pull/56
[#55]: https://github.com/munich-quantum-toolkit/checks/pull/55
[#54]: https://github.com/munich-quantum-toolkit/checks/pull/54
[#53]: https://github.com/munich-quantum-toolkit/checks/pull/53
[#52]: https://github.com/munich-quantum-toolkit/checks/pull/52
[#51]: https://github.com/munich-quantum-toolkit/checks/pull/51
[#50]: https://github.com/munich-quantum-toolkit/checks/pull/50
[#49]: https://github.com/munich-quantum-toolkit/checks/pull/49
[#48]: https://github.com/munich-quantum-toolkit/checks/pull/48
[#47]: https://github.com/munich-quantum-toolkit/checks/pull/47
[#46]: https://github.com/munich-quantum-toolkit/checks/pull/46
[#45]: https://github.com/munich-quantum-toolkit/checks/pull/45
[#44]: https://github.com/munich-quantum-toolkit/checks/pull/44
[#43]: https://github.com/munich-quantum-toolkit/checks/pull/43
[#42]: https://github.com/munich-quantum-toolkit/checks/pull/42
[#41]: https://github.com/munich-quantum-toolkit/checks/pull/41
[#39]: https://github.com/munich-quantum-toolkit/checks/pull/39
[#38]: https://github.com/munich-quantum-toolkit/checks/pull/38
[#37]: https://github.com/munich-quantum-toolkit/checks/pull/37
[#36]: https://github.com/munich-quantum-toolkit/checks/pull/36
[#35]: https://github.com/munich-quantum-toolkit/checks/pull/35
[#33]: https://github.com/munich-quantum-toolkit/checks/pull/33
[#32]: https://github.com/munich-quantum-toolkit/checks/pull/32
[#31]: https://github.com/munich-quantum-toolkit/checks/pull/31
[#30]: https://github.com/munich-quantum-toolkit/checks/pull/30
[#29]: https://github.com/munich-quantum-toolkit/checks/pull/29
[#28]: https://github.com/munich-quantum-toolkit/checks/pull/28
[#27]: https://github.com/munich-quantum-toolkit/checks/pull/27
[#25]: https://github.com/munich-quantum-toolkit/checks/pull/25
[#23]: https://github.com/munich-quantum-toolkit/checks/pull/23
[#20]: https://github.com/munich-quantum-toolkit/checks/pull/20
[#19]: https://github.com/munich-quantum-toolkit/checks/pull/19
[#18]: https://github.com/munich-quantum-toolkit/checks/pull/18
[#17]: https://github.com/munich-quantum-toolkit/checks/pull/17
[#16]: https://github.com/munich-quantum-toolkit/checks/pull/16
[#15]: https://github.com/munich-quantum-toolkit/checks/pull/15
[#14]: https://github.com/munich-quantum-toolkit/checks/pull/14
[#13]: https://github.com/munich-quantum-toolkit/checks/pull/13
[#12]: https://github.com/munich-quantum-toolkit/checks/pull/12
[#11]: https://github.com/munich-quantum-toolkit/checks/pull/11
[#10]: https://github.com/munich-quantum-toolkit/checks/pull/10
[#9]: https://github.com/munich-quantum-toolkit/checks/pull/9
[#7]: https://github.com/munich-quantum-toolkit/checks/pull/7
[#5]: https://github.com/munich-quantum-toolkit/checks/pull/5

<!-- Contributor links (sorted alphabetically) -->

[**@burgholzer**]: https://github.com/burgholzer

<!-- General links -->

[Keep a Changelog]: https://keepachangelog.com/en/1.1.0/
[Common Changelog]: https://common-changelog.org

<!-- Rule links (sorted by rule code) -->

[BIND101]: docs/rules/BIND101.md
[BIND102]: docs/rules/BIND102.md
[BIND103]: docs/rules/BIND103.md
[BIND104]: docs/rules/BIND104.md
[BIND105]: docs/rules/BIND105.md
[BIND106]: docs/rules/BIND106.md
[BIND107]: docs/rules/BIND107.md
[CI101]: docs/rules/CI101.md
[CI102]: docs/rules/CI102.md
[CI103]: docs/rules/CI103.md
[CI104]: docs/rules/CI104.md
[CI105]: docs/rules/CI105.md
[CI106]: docs/rules/CI106.md
[CI107]: docs/rules/CI107.md
[CI108]: docs/rules/CI108.md
[CI109]: docs/rules/CI109.md
[CI110]: docs/rules/CI110.md
[CI111]: docs/rules/CI111.md
[CI112]: docs/rules/CI112.md
[CI113]: docs/rules/CI113.md
[CI114]: docs/rules/CI114.md
[CI115]: docs/rules/CI115.md
[CI116]: docs/rules/CI116.md
[CI117]: docs/rules/CI117.md
[CMAKE101]: docs/rules/CMAKE101.md
[CMAKE102]: docs/rules/CMAKE102.md
[CMAKE103]: docs/rules/CMAKE103.md
[CMAKE104]: docs/rules/CMAKE104.md
[CMAKE105]: docs/rules/CMAKE105.md
[CMAKE106]: docs/rules/CMAKE106.md
[CMAKE107]: docs/rules/CMAKE107.md
[CORE101]: docs/rules/CORE101.md
[CORE102]: docs/rules/CORE102.md
[CORE103]: docs/rules/CORE103.md
[CORE104]: docs/rules/CORE104.md
[CORE105]: docs/rules/CORE105.md
[CORE106]: docs/rules/CORE106.md
[CPP101]: docs/rules/CPP101.md
[CPP102]: docs/rules/CPP102.md
[CPP103]: docs/rules/CPP103.md
[CPP104]: docs/rules/CPP104.md
[CPP105]: docs/rules/CPP105.md
[CPP106]: docs/rules/CPP106.md
[CPP107]: docs/rules/CPP107.md
[CPP108]: docs/rules/CPP108.md
[CPP109]: docs/rules/CPP109.md
[DOC101]: docs/rules/DOC101.md
[DOC102]: docs/rules/DOC102.md
[DOC103]: docs/rules/DOC103.md
[DOC104]: docs/rules/DOC104.md
[DOC105]: docs/rules/DOC105.md
[DOC106]: docs/rules/DOC106.md
[DOC107]: docs/rules/DOC107.md
[DOC108]: docs/rules/DOC108.md
[DOC109]: docs/rules/DOC109.md
[LINT101]: docs/rules/LINT101.md
[LINT102]: docs/rules/LINT102.md
[LINT103]: docs/rules/LINT103.md
[LINT104]: docs/rules/LINT104.md
[LINT105]: docs/rules/LINT105.md
[MLIR101]: docs/rules/MLIR101.md
[MLIR102]: docs/rules/MLIR102.md
[MLIR103]: docs/rules/MLIR103.md
[MLIR104]: docs/rules/MLIR104.md
[MLIR105]: docs/rules/MLIR105.md
[NOX101]: docs/rules/NOX101.md
[NOX102]: docs/rules/NOX102.md
[NOX103]: docs/rules/NOX103.md
[NOX104]: docs/rules/NOX104.md
[NOX105]: https://github.com/munich-quantum-toolkit/checks/blob/v0.0.3/docs/rules/NOX105.md
[NOX106]: docs/rules/NOX106.md
[NOX107]: docs/rules/NOX107.md
[NOX108]: docs/rules/NOX108.md
[NOX109]: docs/rules/NOX109.md
[PKG101]: docs/rules/PKG101.md
[PKG102]: docs/rules/PKG102.md
[PKG103]: docs/rules/PKG103.md
[PKG104]: docs/rules/PKG104.md
[PKG105]: docs/rules/PKG105.md
[PKG106]: docs/rules/PKG106.md
[PKG107]: docs/rules/PKG107.md
[PKG108]: docs/rules/PKG108.md
[PKG109]: docs/rules/PKG109.md
[PKG110]: docs/rules/PKG110.md
[PKG111]: docs/rules/PKG111.md
[PKG112]: docs/rules/PKG112.md
[PKG113]: docs/rules/PKG113.md
[PKG114]: docs/rules/PKG114.md
[PKG115]: docs/rules/PKG115.md
[PKG116]: docs/rules/PKG116.md
[PKG117]: docs/rules/PKG117.md
[PKG118]: docs/rules/PKG118.md
[PKG119]: docs/rules/PKG119.md
[PREK101]: docs/rules/PREK101.md
[PREK102]: docs/rules/PREK102.md
[PREK103]: docs/rules/PREK103.md
[PREK104]: https://github.com/munich-quantum-toolkit/checks/blob/v0.0.3/docs/rules/PREK104.md
[PREK105]: docs/rules/PREK105.md
[PREK106]: docs/rules/PREK106.md
[PREK107]: docs/rules/PREK107.md
[PREK108]: docs/rules/PREK108.md
[PREK109]: docs/rules/PREK109.md
[PREK110]: docs/rules/PREK110.md
[PREK111]: docs/rules/PREK111.md
[PREK112]: docs/rules/PREK112.md
[QDMI101]: docs/rules/QDMI101.md
[QDMI102]: docs/rules/QDMI102.md
[QDMI103]: docs/rules/QDMI103.md
[QISKIT101]: docs/rules/QISKIT101.md
[QISKIT102]: docs/rules/QISKIT102.md
[QISKIT103]: docs/rules/QISKIT103.md
[QISKIT104]: docs/rules/QISKIT104.md
[QISKIT105]: docs/rules/QISKIT105.md
[REL101]: docs/rules/REL101.md
[REL102]: docs/rules/REL102.md
[REL103]: docs/rules/REL103.md
[REL104]: https://github.com/munich-quantum-toolkit/checks/blob/v0.0.3/docs/rules/REL104.md
[REL105]: docs/rules/REL105.md
[REL106]: docs/rules/REL106.md
[REL107]: https://github.com/munich-quantum-toolkit/checks/blob/v0.0.3/docs/rules/REL107.md
[REL108]: docs/rules/REL108.md
[REN101]: docs/rules/REN101.md
[REN102]: docs/rules/REN102.md
[REV101]: docs/rules/REV101.md
[REV102]: docs/rules/REV102.md
[VENDOR101]: docs/rules/VENDOR101.md
[VENDOR102]: docs/rules/VENDOR102.md
[VENDOR103]: docs/rules/VENDOR103.md
