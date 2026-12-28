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
mod discovery;
pub mod edit;
pub mod rules;

use anyhow::{Context, Result, ensure};
use config::Settings;
use diagnostic::Report;
use discovery::{Tree, rst_source};
use rules::{
    Analysis, Check, CppFile, DEPENDENCIES, Dependencies, Project, Release, Rule, SETUP, Sdk,
    Workflow,
};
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

fn first_config(configs: &[&'static str]) -> Result<Option<&'static str>> {
    for &path in configs {
        if Path::new(path).try_exists()? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

pub struct Plan {
    // Supporting inputs have no primary checks of their own.
    tasks: BTreeMap<String, Vec<&'static Rule>>,
    // The in-memory recheck also needs paths whose contents we never read.
    filenames: BTreeSet<String>,
}

impl Plan {
    pub fn new(settings: &Settings, paths: &[PathBuf]) -> Result<Self> {
        let mut tasks = BTreeMap::<String, Vec<&Rule>>::new();
        let requested: BTreeSet<_> = paths.iter().map(|p| relative(p)).collect::<Result<_>>()?;
        let root = requested.contains("") || requested.contains("mqt-checks.toml");
        rules::vendor::plan(settings, &requested, root, &mut tasks)?;
        let selected = |path: &str| root || requested.contains(path);
        let project = selected("pyproject.toml");
        let cmake = selected("cmake") || selected(DEPENDENCIES);
        let mut releases = BTreeSet::new();
        if settings
            .rules
            .iter()
            .any(|r| matches!(r.check, Check::Release(_)))
        {
            for file in ["CHANGELOG.md", "UPGRADING.md"] {
                if (requested.contains("") || requested.contains(file))
                    && Path::new(file).try_exists()?
                {
                    releases.insert(file.to_owned());
                }
            }
        }
        let workflows: BTreeSet<_> = requested
            .iter()
            .filter(|p| workflow(Path::new(p)))
            .cloned()
            .collect();
        let all_workflows = root || requested.contains(".github") || requested.contains(WORKFLOWS);
        let scan_all = |configs: &[&str]| {
            all_workflows || configs.iter().any(|name| requested.contains(*name))
        };
        let mut discovered = BTreeSet::new();
        if settings.rules.iter().any(|rule| match rule.check {
            Check::Workflow { configs, .. } => {
                scan_all(configs) || (configs == [WORKFLOWS] && !workflows.is_empty())
            }
            _ => false,
        }) {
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
        let touched = |paths: &[&str]| {
            root || requested
                .iter()
                .any(|name| paths.iter().any(|path| Path::new(path).starts_with(name)))
        };
        let in_tree = |dir: &str, extension: &str| {
            requested.iter().any(|name| {
                let path = Path::new(name);
                path.starts_with(dir)
                    && (path.extension().is_some_and(|ext| ext == extension) || path.is_dir())
            })
        };
        let script = selected("noxfile.py");
        let patterns = script || in_tree("bindings", "txt");
        let layout = in_tree("python", "pyi");
        let tree = Tree::scan(
            settings,
            &requested,
            selected,
            patterns,
            project || script || layout,
        )?;
        let mut filenames = BTreeSet::new();
        for &rule in &settings.rules {
            let paths = match rule.check {
                Check::Snapshot { .. } => continue,
                Check::Workflow { configs, .. } if scan_all(configs) => &discovered,
                Check::Workflow { .. } => &workflows,
                Check::Markdown(_) => &tree.markdown,
                Check::ProjectDocs { metadata, .. } => {
                    if !settings.allows(rule, metadata) || !Path::new(metadata).try_exists()? {
                        continue;
                    }
                    &tree.docs
                }
                Check::Cpp { .. } => &tree.cpp,
                Check::Release(_) => &releases,
                Check::RstPolicy(_) => {
                    let path = "pyproject.toml";
                    if settings.allows(rule, path)
                        && let Some(example) = tree.rst.iter().find(|f| settings.allows(rule, f))
                        && Path::new(path).try_exists()?
                    {
                        tasks.entry(example.clone()).or_default();
                        tasks.entry(path.into()).or_default().push(rule);
                    }
                    continue;
                }
                Check::Sdk { target, .. } => {
                    let pair = [SETUP, target];
                    if touched(&pair)
                        && pair.iter().all(|p| settings.allows(rule, p))
                        && Path::new(SETUP).try_exists()?
                        && Path::new(target).try_exists()?
                    {
                        tasks.entry(SETUP.into()).or_default();
                        tasks.entry(target.into()).or_default().push(rule);
                    }
                    continue;
                }
                Check::RelatedFiles { paths, .. } => {
                    if touched(paths) && paths.iter().all(|path| settings.allows(rule, path)) {
                        // The first existing file owns the diagnostic. The rest are supporting inputs.
                        let mut primary = Some(rule);
                        for &path in paths {
                            if Path::new(path).try_exists()? {
                                tasks.entry(path.into()).or_default().extend(primary.take());
                            }
                        }
                    }
                    continue;
                }
                Check::Tool { configs, .. } => {
                    if touched(configs)
                        && let Some(path) = first_config(configs)?
                        && settings.allows(rule, path)
                    {
                        tasks.entry(path.into()).or_default().push(rule);
                    }
                    continue;
                }
                Check::Configured {
                    primary, configs, ..
                } => {
                    if (touched(primary) || touched(configs))
                        && let Some(path) = first_config(primary)?
                        && settings.allows(rule, path)
                    {
                        if let Some(config) = first_config(configs)? {
                            if !settings.allows(rule, config) {
                                continue;
                            }
                            tasks.entry(config.into()).or_default();
                        }
                        tasks.entry(path.into()).or_default().push(rule);
                    }
                    continue;
                }
                Check::StubPatterns(_) | Check::PatternPaths(_) => {
                    if !patterns
                        || !settings.allows(rule, "noxfile.py")
                        || !Path::new("noxfile.py").try_exists()?
                    {
                        continue;
                    }
                    let paths = tree.patterns.iter().filter(|p| settings.allows(rule, p));
                    if matches!(rule.check, Check::PatternPaths(_)) {
                        filenames.extend(paths.cloned());
                        tasks.entry("noxfile.py".into()).or_default().push(rule);
                    } else {
                        for path in paths {
                            if script || requested.iter().any(|p| Path::new(path).starts_with(p)) {
                                tasks.entry("noxfile.py".into()).or_default();
                                tasks.entry(path.clone()).or_default().push(rule);
                            }
                        }
                    }
                    continue;
                }
                Check::NoxProject(_) | Check::StubLayout(_) => {
                    let is_layout = matches!(rule.check, Check::StubLayout(_));
                    if (project || script || (is_layout && layout))
                        && settings.allows(rule, "pyproject.toml")
                        && settings.allows(rule, "noxfile.py")
                        && Path::new("pyproject.toml").try_exists()?
                        && Path::new("noxfile.py").try_exists()?
                    {
                        let (primary, related) = if is_layout {
                            filenames.extend(tree.stubs.iter().cloned());
                            ("noxfile.py", "pyproject.toml")
                        } else {
                            ("pyproject.toml", "noxfile.py")
                        };
                        tasks.entry(related.into()).or_default();
                        tasks.entry(primary.into()).or_default().push(rule);
                    }
                    continue;
                }
                Check::Project(_)
                | Check::Nox(_)
                | Check::Script(_)
                | Check::Cmake(_)
                | Check::CmakeProject(_) => {
                    let path = match rule.check {
                        Check::Cmake(_) if cmake => DEPENDENCIES,
                        Check::CmakeProject(_)
                            if (project || cmake)
                                && settings.allows(rule, "pyproject.toml")
                                && Path::new("pyproject.toml").try_exists()? =>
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
                        if matches!(rule.check, Check::Nox(_) | Check::CmakeProject(_)) {
                            tasks.entry("pyproject.toml".into()).or_default();
                        }
                        tasks.entry(path.into()).or_default().push(rule);
                    }
                    continue;
                }
            };
            let mut active = false;
            for path in paths {
                if let Check::ProjectDocs {
                    metadata, applies, ..
                } = rule.check
                    && (!applies(path) || (!selected(metadata) && !tree.markdown.contains(path)))
                {
                    continue;
                }
                if settings.allows(rule, path) {
                    tasks.entry(path.clone()).or_default().push(rule);
                    active = true;
                }
            }
            if active && let Check::ProjectDocs { metadata, .. } = rule.check {
                tasks.entry(metadata.into()).or_default();
            }
            if active && let Check::Workflow { configs, .. } = rule.check {
                if configs == [WORKFLOWS] {
                    // A publisher needs sibling paths, not their contents.
                    filenames.extend(discovered.iter().cloned());
                } else if let Some(config) = first_config(configs)? {
                    tasks.entry(config.into()).or_default();
                }
            }
        }
        Ok(Self { tasks, filenames })
    }

    pub fn report(&self, settings: &Settings) -> Report {
        let mut inputs: Vec<_> = self.tasks.keys().chain(&self.filenames).cloned().collect();
        inputs.sort_unstable();
        inputs.dedup();
        Report {
            schema_version: 1,
            version: env!("MQT_CHECKS_VERSION"),
            selected: settings.rules.iter().map(|r| r.code).collect(),
            inputs,
            diagnostics: vec![],
            skipped: vec![],
            changed: vec![],
        }
    }

    pub fn run(&self, settings: &Settings) -> Result<(Report, Sources)> {
        let mut files = Sources::new();
        let root = std::env::current_dir()?.canonicalize()?;
        for path in self.tasks.keys() {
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
        let mut inputs = Analysis::new(files, &self.filenames);
        inputs.dependencies = files
            .get(DEPENDENCIES)
            .map(|s| Dependencies::parse(s, &self.tasks[DEPENDENCIES], &mut report.skipped))
            .transpose()?;
        inputs.cmake_minimum = files
            .get(rules::CMAKE_ROOT)
            .map(|s| rules::cmake_minimum(s, &mut report.skipped))
            .transpose()?
            .flatten();
        let sdk = files
            .get(SETUP)
            .map(|s| Sdk::parse(s, &mut report.skipped))
            .transpose()?
            .flatten();
        for (path, rules) in &self.tasks {
            let source = &files[path];
            let mut release = None;
            let mut snapshot = None;
            let workflow = rules
                .iter()
                .any(|r| matches!(r.check, Check::Workflow { .. }))
                .then(|| Workflow::parse(source).with_context(|| path.clone()))
                .transpose()?;
            let mut cpp = None;
            for rule in rules {
                let mut found = match rule.check {
                    Check::Snapshot { run, .. } => {
                        let file = match &snapshot {
                            Some(file) => file,
                            None => snapshot
                                .insert(rules::vendor::Snapshot::parse(path, files, settings)?),
                        };
                        run(file)
                    }
                    Check::RelatedFiles { run, .. } => run(path, files),
                    Check::Workflow { run, .. } => run(
                        workflow.as_ref().unwrap(),
                        path,
                        &inputs,
                        &mut report.skipped,
                    )?,
                    Check::Cpp { applies, run } => {
                        if !applies(path, source) || (cpp.is_none() && CppFile::generated(source)) {
                            continue;
                        }
                        let file = match &cpp {
                            Some(file) => file,
                            None => cpp.insert(CppFile::parse(path, source, rules)?),
                        };
                        run(file)
                    }
                    Check::Sdk { run, .. } => {
                        sdk.as_ref().map_or_else(Vec::new, |sdk| run(sdk, source))
                    }
                    Check::Cmake(check) => check(inputs.dependencies.as_ref().unwrap()),
                    Check::CmakeProject(check) => {
                        check(inputs.dependencies.as_ref().unwrap(), inputs.project()?)
                    }
                    Check::Markdown(check) => check(path, source),
                    Check::ProjectDocs { run, .. } => run(path, source, &inputs)?,
                    Check::Release(check) => {
                        check(release.get_or_insert_with(|| Release::parse(path, source)))
                    }
                    Check::RstPolicy(check) => {
                        let example = files.keys().find(|name| rst_source(name)).unwrap();
                        check(inputs.project()?, example)
                    }
                    Check::Configured { run, .. } => run(&inputs)?,
                    Check::Tool { run, .. } => {
                        let doc = if path == "pyproject.toml" {
                            inputs.project()?
                        } else {
                            &Project::parse(source).with_context(|| path.clone())?
                        };
                        run(path, doc).into_iter().collect()
                    }
                    Check::Project(check) => check(inputs.project()?),
                    Check::PatternPaths(check) => {
                        check(inputs.nox()?.unwrap(), &self.filenames, settings)
                    }
                    Check::StubPatterns(check) => check(inputs.nox()?.unwrap(), path, source),
                    Check::StubLayout(check) => {
                        check(inputs.nox()?.unwrap(), inputs.project()?, &self.filenames)
                    }
                    Check::NoxProject(check) => check(inputs.project()?, inputs.nox()?.unwrap())?,
                    Check::Nox(check) => check(
                        inputs.nox()?.unwrap(),
                        inputs.project()?,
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
