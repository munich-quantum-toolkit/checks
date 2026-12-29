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
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from functools import cache
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import Any

PINS = Path(__file__).with_name("corpus.tsv")
INPUTS = (
    ".gitignore",
    ".ignore",
    ".gitattributes",
    "*.md",
    *(f"*.{ext}" for ext in ("c", "h", "cc", "hh", "cpp", "hpp", "cxx", "hxx", "cu", "cuh", "inc")),
    *(f"/docs/_static/logo-{brand}-{theme}.svg" for brand in ("mqt", "mqsc") for theme in ("light", "dark")),
    "/docs/**/*.[rR][sS][tT]",
    "/doc/**/*.[rR][sS][tT]",
    "/CMakeLists.txt",
    "/CMakePresets.json",
    "/cmake/ExternalDependencies.cmake",
    "/cmake/SetupMLIR.cmake",
    "/cmake/InstallMLIR.cmake",
    "/.devcontainer/Dockerfile",
    "/mlir/.clang-tidy",
    "/bindings/mlir/.clang-tidy",
    "/noxfile.py",
    "/python/**/*.pyi",
    "/bindings/**/*.txt",
    "/vendor/*/*/PROVENANCE.json",
    "/vendor/*/*/LICENSE",
    "/pyproject.toml",
    "/.rumdl.toml",
    "/rumdl.toml",
    "/.config/rumdl.toml",
    "/.ruff.toml",
    "/ruff.toml",
    "/ty.toml",
    "/uv.toml",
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
# Sparse patterns without a leading slash match at any depth.
INPUT_SPECS = tuple(":(glob)" + (p[1:] if p.startswith("/") else f"**/{p}") for p in INPUTS)


def fetch(root: Path, repo: str, revision: str) -> None:
    """Materialize only the inputs needed for the checks and review."""
    root.mkdir(parents=True, exist_ok=False)

    def git(*args: str) -> bytes:
        return subprocess.check_output(["git", *args], cwd=root)

    git("init", "-q")
    git("remote", "add", "origin", f"https://github.com/{repo}.git")
    git("fetch", "--quiet", "--depth=1", "--filter=blob:none", "origin", revision)
    git("sparse-checkout", "set", "--no-cone", *INPUTS)
    git("checkout", "--quiet", "--detach", revision)


def fetch_missing(snapshot: tuple[Path, str, str]) -> None:
    """Only expose complete checkouts so an interrupted fetch can be retried."""
    root, slug, revision = snapshot
    if root.exists():
        return
    with TemporaryDirectory(dir=root.parent) as tmp:
        staging = Path(tmp) / root.name
        fetch(staging, slug, revision)
        staging.rename(root)


@cache
def catalog(tool: Path) -> dict[str, dict[str, Any]]:
    """Read the selected catalog once per executable.

    Returns:
        Rule descriptions and fix policies, keyed by code.
    """
    return {r["code"]: r for r in json.loads(subprocess.check_output([tool, "rule", "--all", "--json"]))}


def analyze(tool: Path, root: Path, out: Path | None = None) -> tuple[dict[str, Any], str]:
    """Collect deterministic reports and patches without editing the corpus.

    Returns:
        The report without the version and rule list, and the original patch.

    Raises:
        SystemExit: The executable could not analyze a project.
    """
    codes = sorted(catalog(tool))
    command = [tool, "check", "--isolated", "--select", ",".join(codes)]

    def run(option: str) -> bytes:
        proc = subprocess.run([*command, option], cwd=root, capture_output=True, check=False)
        if proc.returncode not in {0, 1}:
            raise SystemExit(proc.stderr.decode())
        return proc.stdout

    raw = run("--json")
    report = json.loads(raw)
    if sorted(report.pop("selected")) != codes:
        msg = f"Incomplete rule selection in {root} with {tool}"
        raise SystemExit(msg)
    report.pop("version")
    patch = run("--diff")
    if out is not None:
        (out / f"{root.name}.json").write_bytes(raw)
        path = out / f"{root.name}.diff"
        path.write_bytes(patch)
        if patch:
            subprocess.run(["git", "apply", "--check", "--whitespace=nowarn", path.resolve()], cwd=root, check=True)
    return report, patch.decode()


def changes(old: dict[str, Any], new: dict[str, Any]) -> tuple[list[str], set[str]]:
    """Summarize additions and removals, including edits to an existing finding.

    Returns:
        Summary lines and codes whose diagnostics changed.
    """
    before, after = (
        Counter((d["code"], d["replacement"] is not None, json.dumps(d, sort_keys=True)) for d in report["diagnostics"])
        for report in (old, new)
    )
    parts = []
    changed = set()
    for sign, delta in (("+", after - before), ("-", before - after)):
        counts = Counter((code, fixable) for code, fixable, _ in delta.elements())
        for code in sorted({code for code, _ in counts}):
            changed.add(code)
            edits = counts[code, True]
            parts.append(f"{code} {sign}{edits + counts[code, False]} ({edits} fixable)")
    fields = (old.keys() | new.keys()) - {"diagnostics"}
    parts.extend(f"{field} changed" for field in sorted(fields) if old.get(field) != new.get(field))
    return parts, changed


def compare() -> tuple[Path, Path, dict[str, Any]] | None:
    """Write a report and a reviewable diff per project, optionally comparing two revisions.

    Returns:
        The corpus, output directory and data for the offline review, or None after fetching.
    """
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--fetch", action="store_true", help="Fetch missing snapshots and exit")
    parser.add_argument("--binary", type=Path, default=Path("target/release/mqt-checks"))
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--out", type=Path, default=Path("target/impact"))
    args = parser.parse_args()
    snapshots: dict[str, tuple[Path, str, str]] = {}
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
        if repo.casefold() in snapshots:
            parser.error(f"Duplicate corpus checkout: {repo}")
        snapshots[repo.casefold()] = (root, f"{owner}/{repo}", revision)

    if args.fetch:
        args.corpus.mkdir(parents=True, exist_ok=True)
        with ThreadPoolExecutor(max_workers=4) as pool:
            list(pool.map(fetch_missing, snapshots.values()))
        return None

    for root, _, revision in snapshots.values():
        if not (root / ".git").is_dir():
            parser.error(f"Fetch the pinned corpus first. Missing checkout at {root}")
        actual = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
        if actual != revision or subprocess.check_output(["git", "status", "--porcelain"], cwd=root):
            parser.error(f"Unexpected corpus changes in {root}")
        files = subprocess.check_output(["git", "ls-files", "-t", "--", *INPUT_SPECS], cwd=root)
        if any(line.startswith(b"S ") for line in files.splitlines()):
            parser.error(f"Missing tracked inputs at {root}. Fetch into a new directory.")

    binary = args.binary.resolve(strict=True)
    baseline = args.baseline.resolve(strict=True) if args.baseline else None
    current = catalog(binary)
    previous = catalog(baseline) if baseline else {}
    changed = {code for code in previous.keys() & current.keys() if previous[code] != current[code]}
    if baseline:
        old_codes, new_codes = previous.keys(), current.keys()
        for label, codes in (("Added", new_codes - old_codes), ("Removed", old_codes - new_codes)):
            if codes:
                print(f"{label} rules: {', '.join(sorted(codes))}")

    args.out.mkdir(exist_ok=True, parents=True)
    details: list[str] = []
    projects: dict[str, dict[str, Any]] = {}
    for root, slug, revision in snapshots.values():
        repo = root.name
        data, patch = analyze(binary, root, args.out)
        inputs = set(data["inputs"])
        assert all(d["primary"]["path"] in inputs for d in data["diagnostics"])
        projects[repo] = {
            "slug": slug,
            "revision": revision,
            "files": len(inputs),
            "skips": len(data["skipped"]),
            "diagnostics": data["diagnostics"],
        }
        summary = f"{repo}: {len(data['diagnostics'])} findings, {len(data['skipped'])} skips"
        if baseline:
            old, previous_patch = analyze(baseline, root)
            details.append(summary + "\n")
            projects[repo]["before"] = Counter(d["code"] for d in old["diagnostics"])
            delta, codes_changed = changes(old, data)
            changed.update(codes_changed)
            if previous_patch != patch:
                delta.append("patch changed")
            if delta:
                summary += f" | {', '.join(delta)}"
            before_json, after_json = (json.dumps(r, sort_keys=True, indent=2) + "\n" for r in (old, data))
            for kind, before, after in (("json", before_json, after_json), ("diff", previous_patch, patch)):
                details.extend(
                    difflib.unified_diff(
                        before.splitlines(keepends=True),
                        after.splitlines(keepends=True),
                        fromfile=f"before/{repo}.{kind}",
                        tofile=f"after/{repo}.{kind}",
                    )
                )
        print(summary)
    if details:
        (args.out / "details.txt").write_text("".join(details), encoding="utf-8", newline="")
    return (
        args.corpus,
        args.out,
        {
            "version": subprocess.check_output([binary, "--version"], text=True).split()[-1],
            "rules": {code: rule.copy() for code, rule in current.items()},
            "baseline": subprocess.check_output([baseline, "--version"], text=True).split()[-1] if baseline else None,
            "previous": {code: rule["fix"] for code, rule in previous.items()},
            "changed": sorted(changed),
            "projects": projects,
        },
    )


if __name__ == "__main__":
    compare()
