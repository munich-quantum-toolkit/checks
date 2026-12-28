# MQT Checks

Take a maintainer-assigned implementation task through merge by default. Honor
narrower requests such as local work or review only. Preserve unrelated work.

- Start from current `main`. Split independent changes into focused PRs. For a
  rule, start with a failing example and a valid counterexample.
- Set one standard across MQT and MQSC. Use the corpus, including MQT Core, to
  measure adoption work. Keep project exceptions in project configuration.
- Run `cargo test --locked` and review the diff. The
  [contributor guide](docs/development.md) covers linting, corpus comparisons
  and wheel tests.
- Open the PR with [AI disclosure](docs/ai_usage.md) and concrete verification.
  Follow CI, fix failures and inspect any changes in the impact report.
- Merge your own PR once required checks pass on the current head and review
  feedback is resolved. Verify the result on `main` before continuing.

Never bypass repository protections or approve a release on the maintainer's
behalf.
