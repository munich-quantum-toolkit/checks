<!-- Entries in each category are sorted by merge time, with the latest PRs appearing first. -->

# Changelog

All notable changes to this project will be documented in this file.

The format is based on a mixture of [Keep a Changelog] and [Common Changelog].
During the initial `0.0.x` series, patch releases may introduce new checks. Pin
a release and select individual rule codes to control adoption.

## [Unreleased]

### Added

- ✨ Select every rule with `select = ["ALL"]` or `--select ALL`. Repository and
  per-file ignores still apply.
- ✨ Report MQT Python lint jobs that request a missing `ty` hook with [CI101].
  Changes to either the workflow or the root hook configuration trigger the
  check.

## [0.0.1]

_For first-time setup, see [`UPGRADING.md`](UPGRADING.md#001)._

### Added

- ✨ Report missing dependency groups in MQT Nox test sessions with [NOX101].
  The diagnostic points to both the request and the project's dependency groups.
  ([#5]) ([**@burgholzer**])
- ✨ Preview and apply the optional [DOC102] migration from arXiv PDF links to
  abstract pages. ([#5]) ([**@burgholzer**])
- 📦 Run MQT Checks with uvx, prek, pre-commit or a native executable on Linux
  and Windows (x86-64 and ARM64) and macOS (Apple silicon). ([#5])
  ([**@burgholzer**])

<!-- Version links -->

[Unreleased]: https://github.com/munich-quantum-toolkit/checks/compare/v0.0.1...HEAD
[0.0.1]: https://github.com/munich-quantum-toolkit/checks/releases/tag/v0.0.1

<!-- PR links (sorted by PR number in descending order) -->

[#5]: https://github.com/munich-quantum-toolkit/checks/pull/5

<!-- Contributor -->

[**@burgholzer**]: https://github.com/burgholzer

<!-- General links -->

[Keep a Changelog]: https://keepachangelog.com/en/1.1.0/
[Common Changelog]: https://common-changelog.org
[CI101]: docs/rules/CI101.md
[NOX101]: docs/rules/NOX101.md
[DOC102]: docs/rules/DOC102.md
