// Copyright (c) 2026 Munich Quantum Software Company GmbH
// All rights reserved.
//
// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

"use strict";

const $ = (selector) => document.querySelector(selector);
const { rules, version, projects, families, previous, baseline, changed } =
  JSON.parse($("#data").textContent);
const key = "mqt-checks-review-REVIEW_ID";
const policy = {
  safe: "Safe fix",
  migration: "Opt-in migration",
  none: "Diagnostic only",
};
const rows = Object.values(rules);
const repos = Object.entries(projects);
const fmt = (n) => n.toLocaleString("en-US");
const sum = (f) => repos.reduce((n, [, p]) => n + f(p), 0);
const before = (code) => sum((p) => p.before?.[code] ?? 0);
const retired = Object.keys(previous).filter((c) => !Object.hasOwn(rules, c));
const esc = (s) =>
  String(s)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");

$("#version").textContent = version;
document.title = `MQT Checks ${version} · Rule review`;
for (const [id, area] of Object.entries(families))
  $("#family").add(new Option(`${id} · ${area}`, id));
const reach = $("#reach");
for (const name of Object.keys(projects).sort())
  $("#reach optgroup").append(new Option(name, name));
if (!baseline) {
  $("#scope option[value=updates]").remove();
  $("#scope option[value=changed]").remove();
}
for (const r of rows) {
  r.family = r.code.slice(0, -3);
  r.projects = Map.groupBy(r.examples, (e) => e.project);
  r.edits = r.examples.filter((e) => e.replacement !== null).length;
  r.hits = r.examples.length;
  r.recent = baseline
    ? !Object.hasOwn(previous, r.code)
    : r.since === "Unreleased" || r.since === version;
  r.badge = r.recent ? "New" : changed.includes(r.code) ? "Changed" : "";
}
let drafts = {};
try {
  drafts = JSON.parse(localStorage.getItem(key)) || {};
  $("#saved").textContent =
    "Saved in this browser only. Export before closing.";
} catch {
  $("#saved").textContent = "Storage unavailable. Export before closing.";
}
const note = (code) => drafts[code] || {};
const valid = (code) => Object.hasOwn(rules, code);
let current,
  next,
  tab = "guide",
  project = "",
  hit = 0;
const hits = (r) => r.projects.get(reach.value)?.length ?? r.hits;
const sort = {
  projects: (a, b) => b.projects.size - a.projects.size || b.hits - a.hits,
  hits: (a, b) => hits(b) - hits(a),
  recent: (a, b) => Number(b.recent) - Number(a.recent),
  code: () => 0,
};
function matches(r) {
  const q = $("#query").value.trim().toLowerCase();
  const family = $("#family").value;
  if (family && r.family !== family) return false;
  if (
    q &&
    ![r.code, r.name, families[r.family], r.guide].some((text) =>
      text.toLowerCase().includes(q),
    )
  )
    return false;
  if (reach.value === "@multiple" && r.projects.size < 2) return false;
  if (reach.value === "@repeated" && r.hits < 2) return false;
  if (Object.hasOwn(projects, reach.value) && !r.projects.has(reach.value))
    return false;
  const scope = $("#scope").value;
  switch (scope) {
    case "updates":
      return r.badge;
    case "new":
      return r.recent;
    case "changed":
      return r.badge === "Changed";
    case "active":
      return r.hits > 0;
    case "unseen":
      return !r.hits;
    case "pending":
      return !note(r.code).choice;
    case "notes":
      return note(r.code).choice || note(r.code).text;
    default:
      return !scope || scope === r.fix;
  }
}
function list() {
  const cmp = sort[$("#sort").value];
  const ordered = [...rows].sort(
    (a, b) => cmp(a, b) || a.code.localeCompare(b.code),
  );
  const visible = ordered.filter(matches);
  $("#size").textContent = `${visible.length} of ${rows.length} rules`;
  $("#list").innerHTML =
    visible
      .map((r) => {
        const n = note(r.code);
        const tag = n.choice || (n.text ? "Note" : r.badge);
        return `<button class="item" data-code="${r.code}" aria-current="${r.code === current}">
     <span class="row"><span class="code">${r.code}</span><small class="decision">${esc(tag)}</small><small>${fmt(hits(r))}</small></span>
     <span class="name">${esc(r.name)}</span></button>`;
      })
      .join("") || '<p class="fine">No matches. Try resetting filters.</p>';
  const done = rows.filter((r) => note(r.code).choice).length;
  $("#count").textContent = `${done} / ${rows.length} reviewed`;
  $("progress").max = rows.length;
  $("progress").value = done;
  const pos = ordered.findIndex((r) => r.code === current);
  next = ordered
    .slice(pos + 1)
    .concat(ordered.slice(0, pos))
    .find((r) => visible.includes(r) && !note(r.code).choice);
  $("#next").disabled = !next;
  return visible[0];
}
function refreshNotes() {
  const { choice, text = "" } = note(current);
  $("#note").value = text;
  for (const b of $("#choose").children)
    b.setAttribute("aria-pressed", b.textContent === choice);
  list();
}
function persist() {
  try {
    localStorage.setItem(key, JSON.stringify(drafts));
  } catch {
    $("#saved").textContent = "Storage unavailable. Export before closing.";
  }
}
function save(changes) {
  const hadText = Boolean(note(current).text);
  drafts[current] = { ...note(current), ...changes };
  persist();
  if ("choice" in changes || hadText !== Boolean(changes.text)) refreshNotes();
}
function show(code) {
  current = code;
  const r = rules[current];
  hit = 0;
  project = reach.value;
  const stat = (n, label) => `<div><b>${fmt(n)}</b>${label}</div>`;
  const old = previous[code];
  const diff =
    old && r.badge
      ? `Base ${esc(baseline)} · ${fmt(before(code))} → ${fmt(r.hits)} findings${old === r.fix ? "" : " · was " + policy[old]}`
      : "";
  $("#head").innerHTML = `<div class="row"><span class="code">${code}</span>
   <span class="badge ${r.fix}">${policy[r.fix]}</span>${r.badge ? `<span class="badge">${r.badge}</span>` : ""}</div>
   <h1>${esc(r.name)}</h1>
   <p class="fine">${esc(families[r.family])} · ${esc(r.since)} · <a target="_blank" rel="noreferrer" href="https://github.com/munich-quantum-toolkit/checks/pull/${r.pr}">#${r.pr}</a></p>
   <div id="stats">${stat(r.projects.size, "Projects")}${stat(r.hits, "Findings")}${stat(r.edits, "Edits")}</div>
   <div class="fine">${diff}</div>`;
  $("#feedback").textContent = "Review " + code;
  refreshNotes();
  content();
  $("#rail").classList.remove("open");
  $("#browse").setAttribute("aria-expanded", "false");
  const item = $(".item[aria-current=true]");
  if (item) item.scrollIntoView({ block: "nearest" });
  window.scrollTo(0, 0);
}
function go(code) {
  if (location.hash.slice(1) === code) show(code);
  else location.hash = code;
}
function content() {
  for (const button of $("#tabs").children)
    button.setAttribute("aria-pressed", button.dataset.tab === tab);
  const r = rules[current];
  $("#content").innerHTML =
    tab === "guide" ? r.guide : tab === "corpus" ? corpus(r) : findings(r);
}
function findings(r) {
  if (!r.hits)
    return "<p>No findings in these snapshots. The guide contains a failing example and a correction.</p>";
  const results = r.projects.get(project) ?? r.examples;
  const e = results[hit];
  const repo = projects[e.project];
  const link = (pos) =>
    `<a href="https://github.com/${esc(repo.slug)}/blob/${esc(repo.revision)}/${pos.path.split("/").map(encodeURIComponent).join("/")}#L${pos.line}" target="_blank" rel="noreferrer">${esc(pos.path)}:${pos.line}:${pos.column}</a>`;
  const inline = (s) => esc(s).replace(/`([^`\n]+)`/g, "<code>$1</code>");
  const block = (style, pos, value = pos.text) => {
    const body =
      pos.prefix || value || pos.suffix
        ? `<code>${esc(pos.prefix)}<mark>${esc(value)}</mark>${esc(pos.suffix)}</code>`
        : "<em>Empty</em>";
    return `<pre class="${style}">${body}</pre>`;
  };
  return `<select id="project" aria-label="Project"><option value="">All projects</option>
 ${[...r.projects.keys()]
   .sort()
   .map(
     (p) =>
       `<option value="${esc(p)}" ${p === project ? "selected" : ""}>${esc(p)} · ${fmt(r.projects.get(p).length)}</option>`,
   )
   .join("")}</select>
 <div class="row"><button id="prev" ${!hit ? "disabled" : ""}>← Previous</button>
 ${fmt(hit + 1)} / ${fmt(results.length)}
 <button id="more" ${hit === results.length - 1 ? "disabled" : ""}>Next →</button></div>
 <h2>${inline(e.message)}</h2><p>${inline(e.help)}</p>
 <p class="fine">${esc(e.project)} · ${link(e.primary)}</p>
 Current${block("before", e.primary)}
 ${e.replacement === null ? "No automatic edit here." : `Proposed${block("after", e.primary, e.replacement)}`}
 ${e.related ? `<p class="fine">Related · ${link(e.related)}</p>${block("related", e.related)}` : ""}`;
}
function corpus(r) {
  const count = (name) => r.projects.get(name)?.length ?? 0;
  const rank = (name) => (name === project ? Infinity : count(name));
  const table = [...repos]
    .sort(([a], [b]) => rank(b) - rank(a))
    .map(([name, p]) => {
      const n = count(name);
      const old = p.before?.[current] ?? 0;
      const change = baseline && old !== n ? `${fmt(old)} → ` : "";
      const link = n
        ? `<button class="link" data-project="${esc(name)}" aria-label="View ${current} in ${esc(name)} (${fmt(n)})">${fmt(n)}</button>`
        : "0";
      return `<tr aria-current="${name === project}"><td><a href="https://github.com/${esc(p.slug)}/tree/${esc(p.revision)}" target="_blank" rel="noreferrer">${esc(name)}</a> <code>${esc(p.revision.slice(0, 9))}</code></td>
    <td>${change}${link}</td><td>${fmt(p.count)}</td><td>${fmt(p.files)}</td></tr>`;
    });
  const total = (f) => fmt(sum(f));
  const edits = rows.reduce((n, r) => n + r.edits, 0);
  const prior = baseline
    ? ` · ${esc(baseline)} had ${total((p) => Object.values(p.before).reduce((a, b) => a + b, 0))} findings`
    : "";
  return `<h2>${repos.length} public projects · all ${rows.length} rules</h2>
 <p>${total((p) => p.files)} inputs · ${total((p) => p.skips)} skips · ${total((p) => p.count)} findings · ${fmt(edits)} edits${prior}</p>
 ${retired.length ? `<p>Retired since ${esc(baseline)} · ${esc(retired.join(", "))}</p>` : ""}
 <table><thead><tr><th>Project and snapshot</th><th>${current}</th><th>All rules</th><th>Inputs</th></tr></thead>
 <tbody>${table.join("")}</tbody></table>`;
}

$("#list").onclick = (e) => {
  const b = e.target.closest("[data-code]");
  if (b) go(b.dataset.code);
};
$("#query").oninput = list;
$("#query").onkeydown = (e) => {
  if (e.key === "Enter") $("#list button")?.click();
};
for (const el of [$("#scope"), $("#family"), $("#sort")]) el.onchange = list;
function filterProjects() {
  const first = list();
  if (first && !matches(rules[current])) return go(first.code);
  project = reach.value;
  hit = 0;
  if (tab !== "guide") content();
}
reach.onchange = filterProjects;
$("#clear").onclick = () => {
  $("#query").value = $("#scope").value = $("#family").value = "";
  $("#sort").value = "projects";
  reach.value = "";
  filterProjects();
};
$("#browse").onclick = () => {
  const open = $("#rail").classList.toggle("open");
  $("#browse").setAttribute("aria-expanded", open);
  if (open) $("#query").focus();
};
$("#jump").onclick = (e) => {
  e.preventDefault();
  $("#note").focus();
};
for (const b of $("#choose").children)
  b.onclick = () =>
    save({
      choice: note(current).choice === b.textContent ? "" : b.textContent,
    });
$("#note").oninput = (e) => save({ text: e.target.value });
$("#next").onclick = () => go(next.code);
for (const button of $("#tabs").children)
  button.onclick = () => {
    tab = button.dataset.tab;
    content();
  };
function openProject(name) {
  project = name;
  hit = 0;
  tab = "hits";
  content();
  $("#project").focus();
}
$("#content").onchange = (e) => {
  if (e.target.id === "project") openProject(e.target.value);
};
$("#content").onclick = (e) => {
  if (e.target.dataset.project) return openProject(e.target.dataset.project);
  const id = e.target.id;
  if (id === "prev" || id === "more") {
    hit += id === "prev" ? -1 : 1;
    content();
    $("#" + id).focus({ preventScroll: true });
  }
};
const output = $("#output");
function selectAll() {
  output.focus();
  output.select();
  output.scrollTop = 0;
}
function markdown(entries) {
  const text = [`# MQT Checks ${version} feedback`, ""];
  for (const { code, name } of rows) {
    const { choice, text: notes } = entries[code] ?? {};
    if (!choice && !notes) continue;
    text.push(`## ${code} · ${name} · ${choice || "Undecided"}`, "");
    if (notes) text.push(notes, "");
  }
  return text.join("\n");
}
function parseFeedback(text) {
  const [, ...parts] = text.split(/\n\n(?=## [A-Z]+\d{3}\b)/);
  const entries = {};
  for (const part of parts) {
    const [heading, ...paragraphs] = part.split("\n\n");
    const fields =
      /^## ([A-Z]+\d{3}) · .+ · (Keep|Revise|Drop|Undecided)$/.exec(heading);
    if (!fields) return null;
    const [, code, choice] = fields;
    entries[code] = {
      choice: choice === "Undecided" ? "" : choice,
      text: paragraphs.join("\n\n"),
    };
  }
  // Round-trip before saving to verify the version, names, order and uniqueness.
  return parts.length && markdown(entries) === text + "\n" ? entries : null;
}
$("#restore").onclick = () => {
  const input = $("#paste");
  const status = $("#restored");
  const entries = parseFeedback(input.value.replace(/\n$/, ""));
  if (!entries) {
    status.textContent = `Paste a complete feedback export for ${version}. No changes made.`;
    return;
  }
  let added = 0;
  for (const [code, entry] of Object.entries(entries)) {
    if (note(code).choice || note(code).text) continue;
    drafts[code] = entry;
    added++;
  }
  persist();
  refreshNotes();
  input.value = "";
  status.textContent = `Restored ${added} of ${Object.keys(entries).length}. Existing feedback kept.`;
};
$("#export").onclick = () => {
  output.value = markdown(drafts);
  $("#notice").textContent = "";
  $("dialog").showModal();
  selectAll();
};
$("#copy").onclick = async () => {
  selectAll();
  try {
    await navigator.clipboard.writeText(output.value);
    $("#notice").textContent = "Copied. Paste into chat.";
  } catch {
    selectAll();
    $("#notice").textContent =
      "Text selected. Press Ctrl+C or ⌘C, or use Copy in the selection menu.";
  }
};
$("#download").onclick = () => {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(
    new Blob([output.value], { type: "text/markdown;charset=utf-8" }),
  );
  a.download = `MQT-Checks-${version}-feedback.md`;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 30000);
};
$("#close").onclick = () => $("dialog").close();
function route() {
  const code = location.hash.slice(1);
  show(valid(code) ? code : (list()?.code ?? current));
}
window.onhashchange = route;
route();
