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

"""Run the shipped hook against an unpublished wheel and a partially staged file."""

import os
import re
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from textwrap import indent

from impact import INPUT_SPECS


def main(directory: Path) -> None:
    """Use a private uv cache so the test cannot accidentally select a released package."""
    hook = Path(".pre-commit-hooks.yaml").read_text(encoding="utf-8")
    # Development builds exercise the next wheel while the public hook stays on the last release.
    (wheel,) = directory.glob("*.whl")
    version = wheel.name.split("-")[1]
    if ".dev" in version:
        changelog = Path("CHANGELOG.md").read_text(encoding="utf-8")
        release = re.search(r"^## \[(\d+\.\d+\.\d+)\]", changelog, re.MULTILINE)
        assert release, "Missing release in CHANGELOG.md"
        command = f"uvx mqt-checks@{release[1]} check"
        assert command in hook, command
        hook = hook.replace(command, f"uvx mqt-checks@{version} check")
    for runner in ("prek", "pre-commit"):
        check_runner(runner, hook, directory)


def check_runner(runner: str, hook: str, directory: Path) -> None:
    """Prove that edits stay out of the index and preserve unstaged work."""
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        env = {
            **os.environ,
            "UV_NO_INDEX": "1",
            "UV_FIND_LINKS": directory.resolve().as_uri(),
            "UV_CACHE_DIR": str(root / ".cache"),
            "UV_TOOL_DIR": str(root / ".tools"),
        }

        def run(*args: str, status: int = 0) -> str:
            proc = subprocess.run(
                args, check=False, cwd=root, env=env, capture_output=True, text=True, encoding="utf-8"
            )
            assert proc.returncode == status, (runner, args, proc.stdout, proc.stderr)
            return proc.stdout

        def stage(path: str, text: str) -> Path:
            file = root / path
            file.write_text(text, encoding="utf-8")
            run("git", "add", "--", path)
            return file

        run("git", "init", "-q")
        local = 'minimum_prek_version: "0.6.0"\nrepos:\n  - repo: local\n    hooks:\n' + indent(hook, "      ")
        config = stage(
            ".pre-commit-config.yaml",
            local + "        args: [--fix, --allow-migration, CMAKE104]\n"
            "      - {id: rumdl, name: rumdl, entry: rumdl check, language: system, types: [markdown]}\n",
        )
        stage(".rumdl.toml", "[MD052]\nshortcut-syntax = true\n")
        stage("renovate.json", '{"extends": ["config:recommended"]}\n')
        stage("mqt-checks.toml", 'select = ["ALL"]\n')
        header = "[paper](https://arxiv.org/pdf/2311.03454)\n\n<!-- Contributor -->\n\n"
        first = "[**@Ada**]: https://github.com/Ada\n"
        last = "[**@Zoe**]: https://github.com/Zoe\n"
        tail = "\n" + "line\n" * 10
        staged = header + last + first + tail
        note = stage("CHANGELOG.md", staged)
        note.write_text(staged + "unrelated edit\n", encoding="utf-8")
        output = run(runner, "run", "mqt-checks", status=1)
        assert run("git", "show", f":{note.name}") == staged
        expected = (
            header.replace("/pdf/", "/abs/").replace(
                "<!-- Contributor -->", "<!-- Contributor links (sorted alphabetically) -->"
            )
            + first
            + last
            + tail
        )
        assert note.read_text(encoding="utf-8") == expected + "unrelated edit\n", output
        run("git", "add", "--", note.name)
        run(runner, "run", "mqt-checks")

        # Pass only the triggering file. Repairs in other files must stay unstaged.
        header_file = stage("example.hpp", "/// NOLINTNEXTLINE (misc-include-cleaner)\n")
        output = run(runner, "run", "mqt-checks", "--files", "mqt-checks.toml", status=1)
        assert header_file.read_text(encoding="utf-8") == "// NOLINTNEXTLINE(misc-include-cleaner)\n", output
        stage("CMakeLists.txt", "cmake_minimum_required(VERSION 3.28...4.5)\n")
        readme = stage("README.md", "CMake 3.24 or newer.\n")
        output = run(runner, "run", "mqt-checks", "--files", "CMakeLists.txt", status=1)
        assert "CMAKE105" in output, output
        assert readme.read_text(encoding="utf-8") == "CMake 3.28 or newer.\n", output
        assert run("git", "show", ":README.md") == "CMake 3.24 or newer.\n"

        # Observe which filenames the runner passes through the shipped manifest.
        probe = re.sub(r"(?m)^        entry: .*", "        entry: git ls-files --", local)
        config.write_text(probe, encoding="utf-8")
        paths = [
            "CHANGELOG.md",
            "docs/index.rst",
            "docs/nested/page.RST",
            "doc/manual.rst",
            *(f"src/example.{ext}" for ext in ("c", "h", "cc", "hh", "cpp", "hpp", "cxx", "hxx", "cu", "cuh", "inc")),
            "python/mqt/checks.pyi",
            "bindings/sub/patterns.txt",
            "mlir/.clang-tidy",
            "bindings/mlir/.clang-tidy",
            "CMakeLists.txt",
            "CMakePresets.json",
            "cmake/ExternalDependencies.cmake",
            "cmake/SetupMLIR.cmake",
            "cmake/InstallMLIR.cmake",
            ".devcontainer/Dockerfile",
            "vendor/demo/1.0/PROVENANCE.json",
            "vendor/demo/1.0/LICENSE",
            "noxfile.py",
            "pyproject.toml",
            "mqt-checks.toml",
            ".rumdl.toml",
            "rumdl.toml",
            ".config/rumdl.toml",
            "ruff.toml",
            ".ruff.toml",
            "ty.toml",
            "uv.toml",
            "prek.toml",
            ".pre-commit-config.yaml",
            ".pre-commit-config.yml",
            "renovate.json",
            ".github/renovate.jsonc",
            ".gitlab/renovate.json5",
            ".renovaterc",
            ".renovaterc.json5",
            "package.json",
            ".github/workflows/ci.yml",
            ".github/workflows/test.yaml",
        ]
        ignored = [
            "README.txt",
            "src/a.rs",
            "docs/index.py",
            "unrelated/pyproject.toml",
            "bindings/a.pyi",
            "vendor/demo/LICENSE",
            ".github/actions/ci.yml",
        ]
        metadata = [".gitignore", ".gitattributes", ".ignore", "docs/.ignore", "docs/_static/logo-mqt-light.svg"]
        candidates = paths + ignored + metadata
        for path in candidates:
            (root / path).parent.mkdir(parents=True, exist_ok=True)
            (root / path).touch()
        run("git", "add", "--", *candidates)
        # Corpus comparisons read ignore files but run with --isolated.
        tracked = set(run("git", "ls-files", "--", *INPUT_SPECS).splitlines()).intersection(candidates)
        expected_inputs = set(paths + metadata) - {"mqt-checks.toml"}
        assert tracked == expected_inputs, tracked ^ expected_inputs
        output = run(runner, "run", "mqt-checks", "--config", config.name, "--verbose", "--all-files")
        assert set(output.split()).intersection(candidates) == set(paths), output


if __name__ == "__main__":
    main(Path(sys.argv[1]))
