# Copyright (c) 2026 Munich Quantum Software Company GmbH
# All rights reserved.
#
# SPDX-License-Identifier: Apache-2.0
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///

"""Compare checks on local copies of pinned public MQT projects."""

import argparse
import difflib
import json
import subprocess
import sys
from pathlib import Path

PINS = Path(__file__).with_name("corpus.tsv")


def fetch(root: Path, repo: str, revision: str) -> None:
    """Materialize only the inputs consumed by the registered checks."""
    root.mkdir(parents=True, exist_ok=False)

    def git(*args: str) -> bytes:
        return subprocess.check_output(["git", *args], cwd=root)

    git("init", "-q")
    git("remote", "add", "origin", f"https://github.com/{repo}.git")
    git("fetch", "--quiet", "--depth=1", "--filter=blob:none", "origin", revision)
    git(
        "sparse-checkout",
        "set",
        "--no-cone",
        ".gitignore",
        ".gitattributes",
        "*.md",
        *(f"*.{ext}" for ext in ("c", "h", "cc", "hh", "cpp", "hpp", "cxx", "hxx", "cu", "cuh", "inc")),
        "/docs/**/*.rst",
        "/doc/**/*.rst",
        "/cmake/ExternalDependencies.cmake",
        "/noxfile.py",
        "/python/**/*.pyi",
        "/pyproject.toml",
        "/.github/workflows/*.yml",
        "/.github/workflows/*.yaml",
        "/.pre-commit-config.yaml",
        "/.pre-commit-config.yml",
        "/prek.toml",
        "/renovate.json*",
        "/.github/renovate.json*",
        "/.gitlab/renovate.json*",
        "/.renovaterc*",
        "/package.json",
    )
    git("checkout", "--quiet", "--detach", revision)


def analyze(tool: Path, root: Path) -> dict[str, str]:
    """Collect deterministic reports and patches without editing the corpus.

    Returns:
        The machine report and the proposed patch.

    Raises:
        SystemExit: The executable could not analyze a project.
    """
    catalog = json.loads(subprocess.check_output([tool, "rule", "--all", "--json"], cwd=root))
    ids = ",".join(r["code"] for r in catalog)
    result = {}
    for mode in ("json", "diff"):
        proc = subprocess.run(
            [tool, "check", "--isolated", "--select", ids, f"--{mode}"],
            cwd=root,
            capture_output=True,
            encoding="utf-8",
            check=False,
        )
        if proc.returncode not in {0, 1}:
            raise SystemExit(proc.stderr)
        result[mode] = proc.stdout
    return result


def normalize(report: str) -> str:
    """Compare coverage and diagnostics independently of the package version.

    Returns:
        Stable line-oriented JSON for unified diffs.
    """
    parsed = json.loads(report)
    parsed.pop("version")
    return json.dumps(parsed, sort_keys=True, indent=2) + "\n"


def main() -> None:
    """Write a report and a reviewable diff per project, optionally comparing two revisions."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--fetch", action="store_true", help="Fetch missing snapshots and exit")
    parser.add_argument("--binary", type=Path, default=Path("target/release/mqt-checks"))
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--out", type=Path, default=Path("target/impact"))
    args = parser.parse_args()
    for line in PINS.read_text(encoding="utf-8").splitlines()[1:]:
        slug, revision = line.split()
        owner, _, repo = slug.rpartition("/")
        owner = owner or "munich-quantum-toolkit"
        root = args.corpus / repo
        if (
            owner not in {"munich-quantum-toolkit", "munich-quantum-software"}
            or not repo.replace("-", "").replace(".", "").isalnum()
            or len(revision) != 40
            or not all(c in "0123456789abcdef" for c in revision)
        ):
            parser.error("Malformed corpus entry")
        if args.fetch:
            if not root.exists():
                fetch(root, f"{owner}/{repo}", revision)
            continue
        if not (root / ".git").is_dir():
            parser.error(f"Fetch the pinned corpus first. Missing checkout at {root}")
        actual = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
        if actual != revision or subprocess.check_output(["git", "status", "--porcelain"], cwd=root):
            parser.error(f"Unexpected corpus changes in {root}")
        candidate = analyze(args.binary.resolve(strict=True), root)
        args.out.mkdir(exist_ok=True, parents=True)
        for kind, body in candidate.items():
            (args.out / f"{repo}.{kind}").write_text(body, encoding="utf-8")
        data = json.loads(candidate["json"])
        sys.stdout.write(f"{repo}: {len(data['diagnostics'])} findings, {len(data['skipped'])} skips\n")
        if args.baseline:
            previous = analyze(args.baseline.resolve(strict=True), root)
            for kind, current in candidate.items():
                old = previous[kind]
                body = current
                if kind == "json":
                    old = normalize(old)
                    body = normalize(current)
                sys.stdout.writelines(
                    difflib.unified_diff(
                        old.splitlines(keepends=True),
                        body.splitlines(keepends=True),
                        fromfile=f"before/{repo}.{kind}",
                        tofile=f"after/{repo}.{kind}",
                    )
                )


if __name__ == "__main__":
    main()
