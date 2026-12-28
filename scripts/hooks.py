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


def main(directory: Path) -> None:
    """Use a private uv cache so the test cannot accidentally select a released package."""
    hook = (
        Path(".pre-commit-hooks.yaml")
        .read_text(encoding="utf-8")
        .replace(" check\n", " check --select ALL --fix --allow-migration DOC102,CMAKE104\n")
    )
    # Development builds exercise the next wheel while the public hook stays on the last release.
    (wheel,) = directory.glob("*.whl")
    version = wheel.name.split("-")[1]
    if ".dev" in version:
        hook = re.sub(r"mqt-checks@\S+", f"mqt-checks@{version}", hook)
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

        run("git", "init", "-q")
        config = root / ".pre-commit-config.yaml"
        config.write_text("repos:\n  - repo: local\n    hooks:\n" + indent(hook, "      "), encoding="utf-8")
        note = root / "CHANGELOG.md"
        header = "[paper](https://arxiv.org/pdf/2311.03454)\n\n<!-- Contributor -->\n\n"
        first = "[**@Ada**]: https://github.com/Ada\n"
        last = "[**@Zoe**]: https://github.com/Zoe\n"
        tail = "\n" + "line\n" * 10
        staged = header + last + first + tail
        note.write_text(staged, encoding="utf-8")
        run("git", "add", "--", config.name, note.name)
        note.write_text(staged + "unrelated edit\n", encoding="utf-8")
        run(runner, "run", "mqt-checks", status=1)
        assert run("git", "show", f":{note.name}") == staged
        expected = header.replace("/pdf/", "/abs/") + first + last + tail
        assert note.read_text(encoding="utf-8") == expected + "unrelated edit\n"
        run("git", "add", "--", note.name)
        run(runner, "run", "mqt-checks")

        page = root / "docs" / "api.rst"
        page.parent.mkdir()
        page.write_text("API\n===\n", encoding="utf-8")
        (root / "pyproject.toml").write_text(
            '[tool.repo-review.ignore]\nPC170 = "No rST"\n[tool.mqt-checks.severity]\nDOC101 = "error"\n',
            encoding="utf-8",
        )
        run("git", "add", "--", "docs/api.rst", "pyproject.toml")
        output = run(runner, "run", "mqt-checks", "--files", "docs/api.rst", status=1)
        assert "DOC101" in output, output

        dependencies = root / "cmake" / "ExternalDependencies.cmake"
        dependencies.parent.mkdir()
        dependencies.write_text(
            "set(DEP_MINIMUM_VERSION 2.0)\nset(DEP_REV v1.9.9)\nFetchContent_Declare(dep GIT_TAG ${DEP_REV})\n",
            encoding="utf-8",
        )
        run("git", "add", "--", "cmake/ExternalDependencies.cmake")
        output = run(runner, "run", "mqt-checks", "--files", "cmake/ExternalDependencies.cmake", status=1)
        assert "CMAKE101" in output, output

        setup = "cmake/SetupMLIR.cmake"
        archive = f"https://github.com/munich-quantum-software/setup-mlir/archive/{'a' * 40}.tar.gz"
        (root / setup).write_text(
            'set(MQT_MLIR_MIN_VERSION "23.1" CACHE STRING "series")\n'
            'set(MQT_CORE_MLIR_VERSION "23.1.8" CACHE STRING "sdk")\n'
            f"FetchContent_Declare(setup_mlir URL {archive})\n",
            encoding="utf-8",
        )
        guide = root / "docs" / "installation.md"
        table = "| Setting | Default |\n| --- | --- |\n| `MQT_CORE_MLIR_VERSION` | `23.1.7` |\n"
        guide.write_text(table, encoding="utf-8")
        run("git", "add", "--", setup, "docs/installation.md")
        run(runner, "run", "mqt-checks", "--files", setup, status=1)
        assert guide.read_text(encoding="utf-8") == table.replace("23.1.7", "23.1.8")

        dockerfile = ".devcontainer/Dockerfile"
        (root / dockerfile).parent.mkdir()
        (root / dockerfile).write_text(
            f"RUN curl -fsSL {archive} | tar -xz -C /sdk --strip-components=1\n"
            "RUN bash /sdk/installation/setup-mlir.sh -v 23.1.7 -p /opt/llvm\n",
            encoding="utf-8",
        )
        run("git", "add", "--", dockerfile)
        output = run(runner, "run", "mqt-checks", "--files", dockerfile, status=1)
        assert "CORE106" in output, output

        for path in ("mlir/.clang-tidy", "bindings/mlir/.clang-tidy"):
            policy = root / path
            policy.parent.mkdir(parents=True)
            policy.write_text(
                f"# Mirror: mlir/.clang-tidy and bindings/mlir/.clang-tidy must stay identical.\n# {path}\n",
                encoding="utf-8",
            )
            run("git", "add", "--", path)
            output = run(runner, "run", "mqt-checks", "--files", path, status=1)
            assert "MLIR104" in output, output

        snapshot = root / "vendor" / "demo" / "1.0"
        snapshot.mkdir(parents=True)
        (snapshot / "LICENSE").write_text("Example notice", encoding="utf-8")
        (snapshot / "PROVENANCE.json").write_text('{"embedded_version":"1.0","files":{}}', encoding="utf-8")
        run("git", "add", "--", "vendor")
        for path in ("vendor/demo/1.0/PROVENANCE.json", "vendor/demo/1.0/LICENSE"):
            output = run(runner, "run", "mqt-checks", "--files", path, status=1)
            assert "VENDOR102" in output, output

        header_file = root / "example.hpp"
        header_file.write_text("/// NOLINTNEXTLINE (misc-include-cleaner)\n", encoding="utf-8")
        run("git", "add", "--", header_file.name)
        run(runner, "run", "mqt-checks", "--files", header_file.name, status=1)
        assert header_file.read_text(encoding="utf-8") == "// NOLINTNEXTLINE(misc-include-cleaner)\n"

        (root / "pyproject.toml").write_text(
            '[tool.repo-review.ignore]\nGH200 = "We use Renovate"\n[tool.mqt-checks.severity]\nREV101 = "error"\n',
            encoding="utf-8",
        )
        (root / "package.json").write_text("{}\n", encoding="utf-8")
        run("git", "add", "--", "pyproject.toml", "package.json")
        output = run(runner, "run", "mqt-checks", "--files", "package.json", status=1)
        assert "REV101" in output, output
        (root / ".renovaterc.json5").write_text("{}\n", encoding="utf-8")
        run("git", "add", "--", ".renovaterc.json5")
        run(runner, "run", "mqt-checks", "--files", "package.json")

        (root / "pyproject.toml").write_text(
            '[project]\nname = "mqt-demo"\n[tool.mqt-checks.severity]\nBIND104 = "error"\n', encoding="utf-8"
        )
        (root / "noxfile.py").write_text('mqt.nox.stubs(session, modules=["mqt.demo._ext"])\n', encoding="utf-8")
        stub = "python/mqt/demo/_renamed.pyi"
        (root / stub).parent.mkdir(parents=True)
        (root / stub).touch()
        run("git", "add", "--", "noxfile.py", "pyproject.toml", stub)
        output = run(runner, "run", "mqt-checks", "--files", stub, status=1)
        assert "BIND104" in output, output

        patterns = "bindings/sub/patterns.txt"
        (root / patterns).parent.mkdir(parents=True)
        (root / patterns).write_text("demo$:\n    a\ndemo$:\n    b\n", encoding="utf-8")
        (root / "noxfile.py").write_text(
            f'mqt.nox.stubs(session, modules=["mqt.demo._ext"], stubgen_args=["-p", "{patterns}"])\n',
            encoding="utf-8",
        )
        run("git", "add", "--", "noxfile.py", patterns)
        output = run(runner, "run", "mqt-checks", "--files", patterns, status=1)
        assert "BIND105" in output, output

        (root / "pyproject.toml").write_text(
            '[tool.mqt-checks.severity]\nLINT101 = "error"\nLINT102 = "error"\n', encoding="utf-8"
        )
        for path, content, code in (
            ("ruff.toml", '[lint]\nselect = ["F"]\n', "LINT101"),
            (".ruff.toml", '[lint]\nselect = ["F"]\n', "LINT101"),
            ("ty.toml", '[rules]\nall = "warn"\n', "LINT102"),
        ):
            (root / path).write_text(content, encoding="utf-8")
            run("git", "add", "--", "pyproject.toml", path)
            output = run(runner, "run", "mqt-checks", "--files", path, status=1)
            assert code in output, output

        (root / "uv.toml").write_text('required-version = ">=0.13.4"\n', encoding="utf-8")
        run("git", "add", "--", "uv.toml")
        output = run(runner, "run", "mqt-checks", "--files", "uv.toml")
        assert "Passed" in output, output

        # The consumer has only mqt-checks, while the workflow also requests ty.
        workflow = Path(".github/workflows/ci.yml")
        (root / workflow.parent).mkdir(parents=True)
        (root / workflow).write_bytes(workflow.read_bytes())
        run("git", "add", "--", workflow.as_posix())
        for path in (workflow.as_posix(), config.name):
            output = run(runner, "run", "mqt-checks", "--files", path, status=1)
            assert "CI101" in output, output

        (root / "CMakeLists.txt").write_text("cmake_minimum_required(VERSION 3.28...4.5)\n", encoding="utf-8")
        (root / "README.md").write_text("CMake 3.24 or newer.\n", encoding="utf-8")
        run("git", "add", "--", "CMakeLists.txt", "README.md")
        run(runner, "run", "mqt-checks", "--files", "CMakeLists.txt", status=1)
        assert (root / "README.md").read_text(encoding="utf-8") == "CMake 3.28 or newer.\n"

        presets = "CMakePresets.json"
        (root / presets).write_text('{"version":3}', encoding="utf-8")
        (root / workflow).write_text(
            "jobs:\n  lint:\n    uses: munich-quantum-toolkit/workflows/"
            ".github/workflows/reusable-cpp-linter.yml@v3.1.2\n",
            encoding="utf-8",
        )
        run("git", "add", "--", presets, workflow.as_posix())
        output = run(runner, "run", "mqt-checks", "--files", presets, status=1)
        assert "CI110" in output, output


if __name__ == "__main__":
    main(Path(sys.argv[1]))
