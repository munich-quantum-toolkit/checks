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

use crate::{
    config::Settings,
    relative,
    rules::{Check, CppFile},
};
use anyhow::Result;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

fn skipped_dir(name: &std::ffi::OsStr) -> bool {
    matches!(
        name.to_str(),
        Some(".git" | "target" | ".venv" | "vendor" | "build" | "node_modules")
    )
}

pub(super) fn discover(
    root: &Path,
    dirs: Vec<PathBuf>,
    mut visit: impl FnMut(&Path) -> Result<()>,
) -> Result<()> {
    // Start ordinary scans at the checkout root so ignore rules on ancestors apply,
    // including an ignored directory passed directly on the command line.
    let all = dirs.iter().any(|d| root.starts_with(d));
    let walker = ignore::WalkBuilder::new(root)
        .hidden(false)
        .git_global(false)
        .parents(root != Path::new("."))
        .filter_entry(move |e| {
            let path = e.path().strip_prefix(".").unwrap_or(e.path());
            !skipped_dir(e.file_name())
                && (all
                    || dirs
                        .iter()
                        .any(|d| path.starts_with(d) || d.starts_with(path)))
        })
        .build();
    for entry in walker {
        let entry = entry?;
        if entry.file_type().is_some_and(|t| t.is_file()) {
            visit(entry.path())?;
        }
    }
    Ok(())
}

fn rst_source(path: &str) -> bool {
    const SKIP: &[&str] = &[
        "_build",
        "build",
        "vendor",
        "vendored",
        "third_party",
        "fixtures",
        "generated",
    ];
    (path.starts_with("docs/") || path.starts_with("doc/"))
        && !path.split('/').any(|part| SKIP.contains(&part))
}

// A plan probes each candidate once, including missing higher-priority configs.
#[derive(Default)]
pub(super) struct Configs(BTreeMap<&'static str, bool>);

impl Configs {
    pub(super) fn present(&mut self, path: &'static str) -> Result<bool> {
        if let Some(&known) = self.0.get(path) {
            return Ok(known);
        }
        let exists = Path::new(path).try_exists()?;
        self.0.insert(path, exists);
        Ok(exists)
    }

    pub(super) fn first(&mut self, paths: &[&'static str]) -> Result<Option<&'static str>> {
        for &path in paths {
            if self.present(path)? {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }
}

#[derive(Default)]
pub(super) struct Tree {
    pub markdown: BTreeSet<String>,
    pub docs: BTreeSet<String>,
    pub cpp: BTreeSet<String>,
    pub rst: BTreeSet<String>,
    pub patterns: BTreeSet<String>,
    pub stubs: BTreeSet<String>,
}

impl Tree {
    pub(super) fn scan(
        settings: &Settings,
        requested: &BTreeSet<String>,
        selected: impl Fn(&str) -> bool,
        patterns: bool,
        layout: bool,
    ) -> Result<Self> {
        let project = selected("pyproject.toml");
        let wants = |test: fn(&Check) -> bool| settings.rules.iter().any(|r| test(&r.check));
        let markdown = wants(|c| matches!(c, Check::Markdown(_)));
        let docs = wants(|c| matches!(c, Check::ProjectDocs { .. }));
        let all_docs = settings.rules.iter().any(|r| {
            matches!(r.check,
            Check::ProjectDocs {metadata,..} if selected(metadata))
        });
        let rst = wants(|c| matches!(c, Check::Rst(_)));
        let waiver = project && wants(|c| matches!(c, Check::MarkdownProject(_)));
        let cpp = wants(|c| matches!(c, Check::Cpp { .. }));
        let patterns = patterns
            && wants(|c| matches!(c, Check::StubPatterns(_) | Check::PatternPaths(_)))
            && Path::new("noxfile.py").is_file();
        let stubs = layout
            && wants(|c| matches!(c, Check::StubLayout(_)))
            && Path::new("noxfile.py").is_file()
            && Path::new("pyproject.toml").is_file();
        let mut tree = Self::default();
        let mut dirs = Vec::new();
        let mut add = |path: &Path, selected: bool| -> Result<()> {
            let ext = path.extension().and_then(|e| e.to_str());
            match ext {
                Some("md") if docs || markdown => {
                    let name = relative(path)?;
                    if docs
                        && (all_docs || selected)
                        && (matches!(name.as_str(), "README.md" | "AGENTS.md")
                            || name.starts_with("docs/")
                            || name.starts_with("doc/"))
                    {
                        tree.docs.insert(name.clone());
                    }
                    if selected {
                        tree.markdown.insert(name);
                    }
                }
                Some(s) if (waiver || (rst && selected)) && s.eq_ignore_ascii_case("rst") => {
                    let name = relative(path)?;
                    if rst_source(&name) && path.is_file() && !path.is_symlink() {
                        tree.rst.insert(name);
                    }
                }
                _ if cpp && selected && CppFile::supports(path) => {
                    tree.cpp.insert(relative(path)?);
                }
                _ => {}
            }
            Ok(())
        };
        if markdown || docs || cpp || rst {
            for name in requested {
                let path = Path::new(name);
                if name.is_empty() || path.is_dir() {
                    if markdown || cpp || path.starts_with("docs") || path.starts_with("doc") {
                        dirs.push(path.to_owned());
                    }
                } else if !path.iter().any(skipped_dir) {
                    add(path, true)?;
                }
            }
        }
        let all = selected("");
        let mut scan = dirs.clone();
        if (all && rst) || waiver || all_docs {
            scan.extend([PathBuf::from("docs"), PathBuf::from("doc")]);
            if all_docs {
                scan.extend([PathBuf::from("README.md"), PathBuf::from("AGENTS.md")]);
            }
        }
        if patterns {
            scan.push(PathBuf::from("bindings"));
        }
        if stubs {
            scan.push(PathBuf::from("python"));
        }
        if !scan.is_empty() {
            discover(Path::new("."), scan, |file| {
                let file = file.strip_prefix(".").unwrap_or(file);
                if patterns
                    && file.starts_with("bindings")
                    && file.extension().is_some_and(|e| e == "txt")
                    && file.file_name().is_some_and(|n| n != "CMakeLists.txt")
                {
                    tree.patterns.insert(relative(file)?);
                } else if stubs
                    && file.starts_with("python")
                    && file.extension().is_some_and(|e| e == "pyi")
                {
                    tree.stubs.insert(relative(file)?);
                } else {
                    add(file, all || dirs.iter().any(|d| file.starts_with(d)))?;
                }
                Ok(())
            })?;
        }
        Ok(tree)
    }
}
