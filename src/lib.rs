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

const WORKFLOWS: &str = ".github/workflows";
const HOOK_CONFIGS: [&str; 4] = [
    "prek.toml",
    ".pre-commit-config.yaml",
    ".pre-commit-config.yml",
    "pyproject.toml",
];

fn workflow(path: &Path) -> bool {
    path.parent() == Some(Path::new(WORKFLOWS))
        && matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("yaml" | "yml")
        )
}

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
        let mut workflows = BTreeSet::new();
        let mut all_workflows = false;
        let mut hooks_changed = false;
        let wants_docs = settings
            .rules
            .iter()
            .any(|r| matches!(r.check, Check::Markdown(_)));
        let mut project = false;
        for path in paths {
            let name = relative(path)?;
            all_workflows |= matches!(
                name.as_str(),
                "" | ".github" | WORKFLOWS | "mqt-checks.toml"
            );
            hooks_changed |= HOOK_CONFIGS.contains(&name.as_str());
            if workflow(Path::new(&name)) {
                workflows.insert(name.clone());
            }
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
        let explicit = (!all_workflows && hooks_changed).then(|| workflows.clone());
        if (all_workflows || hooks_changed)
            && settings.rules.iter().any(|r| {
                matches!(r.check, Check::WorkflowWithHooks(_))
                    || (all_workflows && matches!(r.check, Check::Workflow(_)))
            })
            && Path::new(WORKFLOWS).try_exists()?
        {
            for entry in fs::read_dir(WORKFLOWS)? {
                let entry = entry?;
                if workflow(&entry.path()) && entry.file_type()?.is_file() {
                    workflows.insert(relative(&entry.path())?);
                }
            }
        }
        let mut needs_hooks = false;
        for &rule in &settings.rules {
            let paths = match rule.check {
                Check::Workflow(_) => explicit.as_ref().unwrap_or(&workflows),
                Check::WorkflowWithHooks(_) => &workflows,
                Check::Markdown(_) => &markdown,
                Check::Nox(_) => {
                    if project
                        && settings.allows(rule, "noxfile.py")
                        && Path::new("noxfile.py").try_exists()?
                    {
                        inputs.insert("noxfile.py".into());
                        inputs.insert("pyproject.toml".into());
                        tasks.push((rule, "noxfile.py".into()));
                    }
                    continue;
                }
            };
            for path in paths {
                if settings.allows(rule, path) {
                    needs_hooks |= matches!(rule.check, Check::WorkflowWithHooks(_));
                    inputs.insert(path.clone());
                    tasks.push((rule, path.clone()));
                }
            }
        }
        if needs_hooks {
            for config in HOOK_CONFIGS {
                if Path::new(config).try_exists()? {
                    inputs.insert(config.into());
                    break;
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
                Check::Workflow(check) => check(&path, source, &mut self.report.skipped)?,
                Check::WorkflowWithHooks(check) => check(&path, &files, &mut self.report.skipped)?,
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
