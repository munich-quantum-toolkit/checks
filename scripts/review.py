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

"""Run the corpus comparison and build the offline rule review."""

import base64
import hashlib
import json
import re
from pathlib import Path
from typing import Any
from urllib.parse import urljoin

from impact import compare
from markdown_it import MarkdownIt

ROOT = Path(__file__).resolve().parents[1]
GUIDES = "https://github.com/munich-quantum-toolkit/checks/blob/main/docs/rules/"
MARKDOWN = MarkdownIt("commonmark", {"html": False}).enable("table").disable("image")


def guide(markdown: str, rules: dict[str, Any]) -> str:
    """Render the CLI guide. Open cross-references inside the offline review.

    Returns:
        HTML for the body of the rule.
    """
    tokens = MARKDOWN.parse(markdown.partition("\n")[2])
    for block in tokens:
        for link in block.children or ():
            if link.type != "link_open":
                continue
            path = str(link.attrGet("href"))
            if path.endswith(".md") and path[:-3] in rules:
                link.attrSet("href", f"#{path[:-3]}")
            else:
                target = urljoin(GUIDES, path)
                link.attrSet("href", target if target.startswith("https://") else "#")
                link.attrSet("target", "_blank")
                link.attrSet("rel", "noreferrer")
    html = MARKDOWN.renderer.render(tokens, MARKDOWN.options, {})
    assert isinstance(html, str)
    return html


def snippet(root: Path, sources: dict[Path, bytes], span: dict[str, Any]) -> dict[str, Any]:
    """Split the affected lines at the diagnostic byte offsets.

    Returns:
        The location, selected text and surrounding line fragments.

    Raises:
        ValueError: A finding leaves the checkout or its byte offsets are invalid.
    """
    path = (root / span["path"]).resolve(strict=True)
    if not path.is_relative_to(root):
        msg = f"Finding outside snapshot: {path}"
        raise ValueError(msg)
    if path not in sources:
        sources[path] = path.read_bytes()
    source = sources[path]
    start, end = span["bytes"]["start"], span["bytes"]["end"]
    if not 0 <= start <= end <= len(source):
        msg = f"Invalid finding range in {path}"
        raise ValueError(msg)
    left = source.rfind(b"\n", 0, start) + 1
    right = source.find(b"\n", max(start, end - 1))
    right = len(source) if right < 0 else right + 1
    prefix = source[left:start].decode()
    assert len(prefix) + 1 == span["column"], path
    return {
        "path": span["path"],
        "line": span["line"],
        "column": span["column"],
        "prefix": prefix,
        "text": source[start:end].decode(),
        "suffix": source[end:right].decode(),
    }


def render(corpus: Path, out: Path, data: dict[str, Any]) -> None:
    """Combine the current rule guides and verified findings into one standalone page."""
    rules = data["rules"]
    data["families"] = dict(
        re.findall(r"^### ([A-Z]+) · (.+)$", (ROOT / "docs/usage.md").read_text(encoding="utf-8"), re.MULTILINE)
    )
    changelog = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    for section in changelog.split("\n## [")[1:]:
        for code, pr in re.findall(r"^- \*\*\[([A-Z]+\d{3})\]\*\* .*?\[#(\d+)\]", section, re.DOTALL | re.MULTILINE):
            if code in rules:
                rules[code].update(since=section.partition("]")[0], pr=int(pr))
    for code, rule in rules.items():
        assert rule["code"] == code
        assert rule["fix"] in {"none", "safe", "migration"}
        assert code[:-3] in data["families"]
        assert "since" in rule
        rule.update(guide=guide(rule.pop("explanation"), rules), examples=[])
    for name, project in data["projects"].items():
        root = (corpus / name).resolve(strict=True)
        sources: dict[Path, bytes] = {}
        findings = project.pop("diagnostics")
        project["count"] = len(findings)
        for finding in findings:
            rule = rules[finding["code"]]
            assert finding["replacement"] is None or rule["fix"] != "none"
            related = finding["related"]
            rule["examples"].append({
                "project": name,
                "message": finding["message"],
                "help": finding["help"],
                "primary": snippet(root, sources, finding["primary"]),
                "related": snippet(root, sources, related) if related is not None else None,
                "replacement": finding["replacement"],
            })
    payload = json.dumps(data, ensure_ascii=False, separators=(",", ":")).replace("<", r"\u003c")
    page = Path(__file__).with_suffix(".html").read_text(encoding="utf-8")
    for brand in ("mqt", "mqsc"):
        for theme in ("light", "dark"):
            logo = f"logo-{brand}-{theme}.svg"
            raw = (corpus / ".github/docs/_static" / logo).read_bytes()
            assert page.count(logo) == 1
            page = page.replace(logo, "data:image/svg+xml;base64," + base64.b64encode(raw).decode())
    key = hashlib.sha256(payload.encode()).hexdigest()[:16]
    script = Path(__file__).with_suffix(".js").read_text(encoding="utf-8").replace("REVIEW_ID", key)
    style = Path(__file__).with_suffix(".css").read_text(encoding="utf-8")
    page = page.replace('<link rel="stylesheet" href="review.css" />', f"<style>{style}</style>")
    page = page.replace('<script src="review.js"></script>', f"<script>{script}</script>")
    assert page.count('"REVIEW_DATA"') == 1
    assert key in page
    assert style in page
    page = page.replace('"REVIEW_DATA"', payload)
    (out / "review.html").write_text(page, encoding="utf-8", newline="")


if __name__ == "__main__" and (comparison := compare()):
    render(*comparison)
