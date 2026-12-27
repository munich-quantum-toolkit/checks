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

"""Verify the installed wheel independently of the source tree."""

import json
import subprocess
import sys
import tomllib
from pathlib import Path
from tempfile import TemporaryDirectory


def main(directory: Path) -> None:
    """Check packaging, diagnostics, opt-in fixes and configuration errors."""
    (wheel,) = directory.resolve().glob("*.whl")
    version = tomllib.loads(Path("pyproject.toml").read_text(encoding="utf-8"))["project"]["version"]
    with TemporaryDirectory() as work:

        def run(*args: str, status: int = 0) -> str:
            result = subprocess.run(
                ["uvx", "--isolated", "--offline", "--from", str(wheel), "mqt-checks", *args],
                cwd=work,
                check=False,
                capture_output=True,
                text=True,
                encoding="utf-8",
            )
            assert result.returncode == status, (result.stdout, result.stderr)
            return result.stdout

        assert run("--version").strip() == f"mqt-checks {version}"
        rules = json.loads(run("rule", "--all", "--json"))
        fixes = {r["code"]: r["fix"] for r in rules}
        assert fixes["BIND101"] == "migration"
        assert fixes["BIND102"] == "safe"
        assert fixes["REV101"] == fixes["REV102"] == "none"
        assert fixes["CI101"] == fixes["CI102"] == fixes["CI103"] == "none"
        assert fixes["CMAKE101"] == fixes["CORE101"] == "none"
        assert fixes["CMAKE102"] == fixes["MLIR101"] == fixes["CORE102"] == "migration"
        assert fixes["CPP101"] == "none"
        assert fixes["CPP102"] == fixes["CPP103"] == "safe"
        assert fixes["NOX101"] == fixes["NOX102"] == fixes["REL101"] == "none"
        assert fixes["REL102"] == fixes["REL103"] == "safe"
        assert fixes["PKG101"] == "none"
        assert fixes["PKG102"] == fixes["NOX103"] == "safe"
        assert fixes["DOC101"] == "none"
        assert fixes["DOC102"] == "migration"
        run("check", "--select", "INVALID", status=2)
        note = Path(work) / "note.md"
        note.write_bytes(b"[a](https://arxiv.org/pdf/2311.03454v2.pdf)\r\n")
        report = json.loads(run("check", "--select", "DOC", "--json", status=1))
        assert report["version"] == version
        assert report["diagnostics"][0]["primary"]["column"] == 5
        run("check", "--select", "DOC102", "--fix", "--allow-migration", "DOC102")
        assert note.read_bytes() == b"[a](https://arxiv.org/abs/2311.03454v2)\r\n"
        run("check", "--select", "DOC102")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
