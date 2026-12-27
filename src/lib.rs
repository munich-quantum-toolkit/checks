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
use rules::{Analysis, Check, DEPENDENCIES, Dependencies, Project, Rule, Workflow};
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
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

fn discover(path: &Path, extension: &str, files: &mut BTreeSet<String>) -> Result<()> {
    let walker = ignore::WalkBuilder::new(path)
        .hidden(false)
        .git_global(false)
        .parents(extension == "rst")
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
            && entry.path().extension().is_some_and(|s| s == extension)
        {
            files.insert(relative(entry.path())?);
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
        && path.ends_with(".rst")
        && !path.split('/').any(|part| SKIP.contains(&part))
}

pub struct Plan {
    inputs: Vec<String>,
    tasks: Vec<(&'static Rule, String)>,
}

impl Plan {
    pub fn new(settings: &Settings, paths: &[PathBuf]) -> Result<Self> {
        let mut tasks = Vec::new();
        let mut inputs = BTreeSet::new();
        let mut markdown = BTreeSet::new();
        let mut releases = BTreeSet::new();
        let mut rst = BTreeSet::new();
        let mut workflows = BTreeSet::new();
        let mut requested = BTreeSet::new();
        let wants_rst = settings
            .rules
            .iter()
            .any(|r| matches!(r.check, Check::RstPolicy(_)));
        let wants_docs = settings
            .rules
            .iter()
            .any(|r| matches!(r.check, Check::Markdown(_)));
        let wants_releases = settings
            .rules
            .iter()
            .any(|r| matches!(r.check, Check::Release(_)));
        for path in paths {
            let name = relative(path)?;
            if wants_releases {
                for file in ["CHANGELOG.md", "UPGRADING.md"] {
                    if (name.is_empty() || name == file) && Path::new(file).try_exists()? {
                        releases.insert(file.to_owned());
                    }
                }
            }
            if !name.contains('/') || matches!(name.as_str(), WORKFLOWS | DEPENDENCIES) {
                requested.insert(name.clone());
            } else if workflow(Path::new(&name)) {
                workflows.insert(name.clone());
            }
            if wants_rst && rst_source(&name) && path.is_file() && !path.is_symlink() {
                rst.insert(name);
            } else if wants_docs && name.ends_with(".md") && !path.is_dir() {
                markdown.insert(name);
            } else if (wants_docs || wants_rst) && path.is_dir() {
                if wants_docs {
                    discover(path, "md", &mut markdown)?;
                }
                if wants_rst
                    && !path.is_symlink()
                    && matches!(name.split('/').next(), Some("docs" | "doc"))
                {
                    discover(path, "rst", &mut rst)?;
                }
            }
        }
        let root = requested.contains("") || requested.contains("mqt-checks.toml");
        let project = root || requested.contains("pyproject.toml");
        if wants_rst && project {
            for dir in [Path::new("docs"), Path::new("doc")] {
                if dir.is_dir() && !dir.is_symlink() {
                    discover(dir, "rst", &mut rst)?;
                }
            }
        }
        let all_workflows = root || requested.contains(".github") || requested.contains(WORKFLOWS);
        let scan_all = |configs: &[&str]| {
            all_workflows || configs.iter().any(|name| requested.contains(*name))
        };
        let mut discovered = BTreeSet::new();
        if settings
            .rules
            .iter()
            .any(|r| matches!(r.check, Check::Workflow { configs, .. } if scan_all(configs)))
        {
            discovered.clone_from(&workflows);
            if Path::new(WORKFLOWS).try_exists()? {
                for entry in fs::read_dir(WORKFLOWS)? {
                    let entry = entry?;
                    if workflow(&entry.path()) && entry.file_type()?.is_file() {
                        discovered.insert(relative(&entry.path())?);
                    }
                }
            }
        }
        for &rule in &settings.rules {
            let paths = match rule.check {
                Check::Workflow { configs, .. } if scan_all(configs) => &discovered,
                Check::Workflow { .. } => &workflows,
                Check::Markdown(_) => &markdown,
                Check::Release(_) => &releases,
                Check::RstPolicy(_) => {
                    let path = "pyproject.toml";
                    if settings.allows(rule, path)
                        && let Some(example) = rst
                            .iter()
                            .find(|f| rst_source(f) && settings.allows(rule, f))
                        && Path::new(path).try_exists()?
                    {
                        inputs.insert(example.clone());
                        inputs.insert(path.into());
                        tasks.push((rule, path.into()));
                    }
                    continue;
                }
                Check::Project(_) | Check::Nox(_) | Check::Script(_) | Check::Cmake(_) => {
                    let path = match rule.check {
                        Check::Cmake(_)
                            if root
                                || requested.contains("cmake")
                                || requested.contains(DEPENDENCIES) =>
                        {
                            DEPENDENCIES
                        }
                        Check::Project(_) if project => "pyproject.toml",
                        Check::Nox(_) if project => "noxfile.py",
                        Check::Nox(_) | Check::Script(_)
                            if root || requested.contains("noxfile.py") =>
                        {
                            "noxfile.py"
                        }
                        _ => continue,
                    };
                    if settings.allows(rule, path) && Path::new(path).try_exists()? {
                        inputs.insert(path.into());
                        if matches!(rule.check, Check::Nox(_)) {
                            inputs.insert("pyproject.toml".into());
                        }
                        tasks.push((rule, path.into()));
                    }
                    continue;
                }
            };
            let previous = tasks.len();
            for path in paths {
                if settings.allows(rule, path) {
                    inputs.insert(path.clone());
                    tasks.push((rule, path.clone()));
                }
            }
            if tasks.len() != previous
                && let Check::Workflow { configs, .. } = rule.check
            {
                for &config in configs {
                    if Path::new(config).try_exists()? {
                        inputs.insert(config.into());
                        break;
                    }
                }
            }
        }
        Ok(Self {
            inputs: inputs.into_iter().collect(),
            tasks,
        })
    }

    pub fn report(&self, settings: &Settings) -> Report {
        Report {
            schema_version: 1,
            version: env!("MQT_CHECKS_VERSION"),
            selected: settings.rules.iter().map(|r| r.code).collect(),
            inputs: self.inputs.clone(),
            diagnostics: vec![],
            skipped: vec![],
            changed: vec![],
        }
    }

    pub fn run(&self, settings: &Settings) -> Result<(Report, Sources)> {
        let mut files = Sources::new();
        let root = std::env::current_dir()?.canonicalize()?;
        for path in &self.inputs {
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
        Ok((self.analyze(settings, &files)?, files))
    }

    fn analyze(&self, settings: &Settings, files: &Sources) -> Result<Report> {
        let mut report = self.report(settings);
        let project = self
            .tasks
            .iter()
            .any(|(rule, _)| {
                matches!(
                    rule.check,
                    Check::Project(_) | Check::RstPolicy(_) | Check::Nox(_)
                )
            })
            .then(|| Project::parse(&files["pyproject.toml"]))
            .transpose()?;
        let dependencies = files
            .get(DEPENDENCIES)
            .map(|s| Dependencies::parse(s, &mut report.skipped))
            .transpose()?;
        let inputs = Analysis::new(files);
        let mut parsed = BTreeMap::new();
        let mut workflows = BTreeMap::new();
        for (rule, path) in &self.tasks {
            let source = &files[path];
            let mut found = match rule.check {
                Check::Workflow { run, .. } => {
                    let workflow = match workflows.entry(path) {
                        Entry::Vacant(slot) => {
                            slot.insert(Workflow::parse(source).with_context(|| path.clone())?)
                        }
                        Entry::Occupied(slot) => slot.into_mut(),
                    };
                    run(workflow, path, &inputs, &mut report.skipped)?
                }
                Check::Cmake(check) => check(dependencies.as_ref().unwrap()),
                Check::Markdown(check) => check(path, source),
                Check::Release(check) => {
                    let parser = parsed
                        .entry(path)
                        .or_insert_with(|| pulldown_cmark::Parser::new(source));
                    check(path, source, parser.reference_definitions())
                }
                Check::RstPolicy(check) => {
                    let example = files.keys().find(|name| rst_source(name)).unwrap();
                    check(project.as_ref().unwrap(), example)
                }
                Check::Project(check) => check(project.as_ref().unwrap()),
                Check::Nox(check) => check(
                    inputs.nox()?.unwrap(),
                    project.as_ref().unwrap(),
                    &mut report.skipped,
                ),
                Check::Script(check) => check(inputs.nox()?.unwrap())?,
            };
            for finding in &mut found {
                ensure!(
                    finding.code == rule.code && finding.primary.path == *path,
                    "Invalid finding from {}",
                    rule.code
                );
                ensure!(
                    finding.replacement.is_none() || rule.fix != rules::Fix::None,
                    "Undeclared edit from {}",
                    rule.code
                );
                if let Some(severity) = settings.severity.get(rule.code) {
                    finding.severity = *severity;
                }
            }
            report.diagnostics.extend(found);
        }
        report.diagnostics.sort_by(|a, b| {
            (&a.primary.path, a.primary.bytes.start, a.code).cmp(&(
                &b.primary.path,
                b.primary.bytes.start,
                b.code,
            ))
        });
        Ok(report)
    }
}
