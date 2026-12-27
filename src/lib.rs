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

pub mod config;
pub mod diagnostic;
pub mod edit;
pub mod rules;

use anyhow::{Context, Result, ensure};
use config::Settings;
use diagnostic::Report;
use rules::{Check, Rule};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

pub type Sources = BTreeMap<String, String>;

fn relative(path: &Path) -> Result<String> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => (),
            Component::Normal(name) => parts.push(name.to_str().context("Expected UTF-8 path")?),
            _ => anyhow::bail!("Expected a repository-relative path: {}", path.display()),
        }
    }
    Ok(parts.join("/"))
}

fn discover(path: &Path, files: &mut BTreeSet<String>) -> Result<()> {
    let walker = ignore::WalkBuilder::new(path)
        .hidden(false)
        .git_global(false)
        .parents(false)
        .filter_entry(|e| {
            !matches!(
                e.file_name().to_str(),
                Some(".git" | "target" | ".venv" | "vendor" | "build" | "node_modules")
            )
        })
        .build();
    for entry in walker {
        let entry = entry?;
        if entry.file_type().is_some_and(|t| t.is_file())
            && entry.path().extension().is_some_and(|s| s == "md")
        {
            files.insert(relative(entry.path())?);
        }
    }
    Ok(())
}

pub struct Plan {
    pub report: Report,
    tasks: Vec<(&'static Rule, String)>,
}

impl Plan {
    pub fn new(settings: &Settings, paths: &[PathBuf]) -> Result<Self> {
        let mut tasks = Vec::new();
        let mut inputs = BTreeSet::new();
        let mut markdown = BTreeSet::new();
        let wants_docs = settings
            .rules
            .iter()
            .any(|r| matches!(r.check, Check::Markdown(_)));
        let mut project = false;
        for path in paths {
            let name = relative(path)?;
            project |= matches!(
                name.as_str(),
                "" | "noxfile.py" | "pyproject.toml" | "mqt-checks.toml"
            );
            if wants_docs {
                if name.ends_with(".md") && !path.is_dir() {
                    markdown.insert(name);
                } else if path.is_dir() {
                    discover(path, &mut markdown)?;
                }
            }
        }
        for &rule in &settings.rules {
            match rule.check {
                Check::Markdown(_) => {
                    for path in &markdown {
                        if settings.allows(rule, path) {
                            inputs.insert(path.clone());
                            tasks.push((rule, path.clone()));
                        }
                    }
                }
                Check::Nox(_) => {
                    if project
                        && settings.allows(rule, "noxfile.py")
                        && Path::new("noxfile.py").try_exists()?
                    {
                        inputs.insert("noxfile.py".into());
                        inputs.insert("pyproject.toml".into());
                        tasks.push((rule, "noxfile.py".into()));
                    }
                }
            }
        }
        Ok(Self {
            report: Report {
                schema_version: 1,
                version: env!("MQT_CHECKS_VERSION"),
                selected: settings.rules.iter().map(|r| r.code).collect(),
                inputs: inputs.into_iter().collect(),
                diagnostics: vec![],
                skipped: vec![],
                changed: vec![],
            },
            tasks,
        })
    }

    pub fn run(mut self, settings: &Settings) -> Result<(Report, Sources)> {
        let mut files = Sources::new();
        let root = std::env::current_dir()?.canonicalize()?;
        for path in &self.report.inputs {
            if path == "pyproject.toml" && !Path::new(path).try_exists()? {
                files.insert(path.clone(), String::new());
                continue;
            }
            let meta = fs::symlink_metadata(path).with_context(|| path.clone())?;
            ensure!(
                meta.is_file() && Path::new(path).canonicalize()?.starts_with(&root),
                "Expected a regular file in this checkout: {path}"
            );
            files.insert(
                path.clone(),
                fs::read_to_string(path).with_context(|| path.clone())?,
            );
        }
        for (rule, path) in self.tasks {
            let source = &files[&path];
            let mut found = match rule.check {
                Check::Markdown(check) => check(&path, source),
                Check::Nox(check) => {
                    check(source, &files["pyproject.toml"], &mut self.report.skipped)?
                }
            };
            for finding in &mut found {
                ensure!(
                    finding.code == rule.code && finding.primary.path == path,
                    "Invalid finding from {}",
                    rule.code
                );
                ensure!(
                    finding.replacement.is_none() || rule.fix == rules::Fix::Migration,
                    "Undeclared edit from {}",
                    rule.code
                );
                finding.severity = settings
                    .severity
                    .get(rule.code)
                    .copied()
                    .unwrap_or_default();
            }
            self.report.diagnostics.extend(found);
        }
        self.report.diagnostics.sort_by(|a, b| {
            (&a.primary.path, a.primary.bytes.start, a.code).cmp(&(
                &b.primary.path,
                b.primary.bytes.start,
                b.code,
            ))
        });
        Ok((self.report, files))
    }
}
