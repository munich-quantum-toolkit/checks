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
use diagnostic::{Finding, Report, Violation};
use discovery::Tree;
use rules::{
    Analysis, Check, CppFile, DEPENDENCIES, Dependencies, INSTALL, Release, Rule, SETUP, Sdk,
    Workflow,
};
use std::{
    cell::OnceCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

pub type Sources = BTreeMap<String, String>;
type Tasks = BTreeMap<String, Vec<&'static Rule>>;
type NativeJob<'a> = (&'a str, &'a str, &'a [&'static Rule]);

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
    settings: Settings,
    // Supporting inputs have no primary checks of their own.
    tasks: Tasks,
    // The in-memory recheck also needs paths whose contents we never read.
    filenames: BTreeSet<String>,
}

fn cached<T>(cell: &OnceCell<T>, parse: impl FnOnce() -> Result<T>) -> Result<&T> {
    if let Some(value) = cell.get() {
        return Ok(value);
    }
    let value = parse()?;
    Ok(cell.get_or_init(|| value))
}

impl Plan {
    pub fn new(settings: Settings, paths: &[PathBuf]) -> Result<Self> {
        let mut tasks = Tasks::new();
        let mut requested: BTreeSet<_> =
            paths.iter().map(|p| relative(p)).collect::<Result<_>>()?;
        // A hook receiving the standalone config must reevaluate every selected rule.
        if requested.remove("mqt-checks.toml") {
            requested.insert(String::new());
        }
        let root = requested.contains("");
        rules::vendor::plan(&settings, &requested, &mut tasks)?;
        let selected = |path: &str| root || requested.contains(path);
        let project = selected("pyproject.toml");
        let mut releases = BTreeSet::new();
        if settings
            .rules
            .iter()
            .any(|r| matches!(r.check, Check::Release(_)))
        {
            for file in ["CHANGELOG.md", "UPGRADING.md"] {
                if selected(file) && Path::new(file).try_exists()? {
                    releases.insert(file.to_owned());
                }
            }
        }
        let workflows: BTreeSet<_> = requested
            .iter()
            .filter(|p| workflow(Path::new(p)))
            .cloned()
            .collect();
        let all_workflows = selected(".github") || selected(WORKFLOWS);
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
            requested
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
            &settings,
            &requested,
            selected,
            patterns,
            project || script || layout,
        )?;
        let mut filenames = BTreeSet::new();
        for &rule in &settings.rules {
            let allowed = |path: &str| settings.allows(rule, path);
            let mut pair = |tasks: &mut Tasks, primary: &str, related: &str| -> Result<()> {
                let stubs = matches!(rule.check, Check::StubLayout(_));
                let sdk = matches!(rule.check, Check::Sdk { .. });
                if (touched(&[primary, related])
                    || (stubs && layout)
                    || (sdk && touched(&[INSTALL])))
                    && allowed(primary)
                    && allowed(related)
                    && Path::new(primary).try_exists()?
                    && Path::new(related).try_exists()?
                {
                    if sdk && Path::new(INSTALL).try_exists()? {
                        if !allowed(INSTALL) {
                            return Ok(());
                        }
                        tasks.entry(INSTALL.into()).or_default();
                    }
                    if stubs {
                        filenames.extend(tree.stubs.iter().cloned());
                    }
                    tasks.entry(related.into()).or_default();
                    tasks.entry(primary.into()).or_default().push(rule);
                }
                Ok(())
            };
            let many = |tasks: &mut Tasks, paths: &BTreeSet<String>| {
                for path in paths {
                    if allowed(path) {
                        tasks.entry(path.clone()).or_default().push(rule);
                    }
                }
            };
            let mut configured =
                |primary: &[&'static str], configs: &[&'static str]| -> Result<()> {
                    if (touched(primary) || touched(configs))
                        && let Some(path) = first_config(primary)?
                        && allowed(path)
                    {
                        if let Some(config) = first_config(configs)? {
                            if !allowed(config) {
                                return Ok(());
                            }
                            tasks.entry(config.into()).or_default();
                        }
                        tasks.entry(path.into()).or_default().push(rule);
                    }
                    Ok(())
                };
            match rule.check {
                Check::Snapshot { .. } => {}
                Check::Tool { configs, .. } => configured(configs, &[])?,
                Check::Configured {
                    primary, configs, ..
                } => configured(primary, configs)?,
                Check::Project(_) => configured(&["pyproject.toml"], &[])?,
                Check::Cmake(_) => configured(&[DEPENDENCIES], &[])?,
                Check::Script(_) => configured(&["noxfile.py"], &[])?,
                Check::Nox(_) => configured(&["noxfile.py"], &["pyproject.toml"])?,
                Check::MarkdownProject(_) => {
                    if tree.rst.is_empty() {
                        configured(&["pyproject.toml"], &[])?;
                    } else if project && allowed("pyproject.toml") {
                        filenames.extend(tree.rst.iter().filter(|path| allowed(path)).cloned());
                    }
                }
                Check::Rst(_) => {
                    for path in &tree.rst {
                        if allowed(path) && touched(&[path]) {
                            tasks.entry(path.clone()).or_default().push(rule);
                        }
                    }
                }
                Check::Sdk { target, .. } => pair(&mut tasks, target, SETUP)?,
                Check::CmakeProject(_) => pair(&mut tasks, DEPENDENCIES, "pyproject.toml")?,
                Check::NoxProject(_) => pair(&mut tasks, "pyproject.toml", "noxfile.py")?,
                Check::StubLayout(_) => pair(&mut tasks, "noxfile.py", "pyproject.toml")?,
                Check::Markdown(_) => many(&mut tasks, &tree.markdown),
                Check::Cpp { .. } => many(&mut tasks, &tree.cpp),
                Check::Release(_) => many(&mut tasks, &releases),
                Check::RelatedFiles { paths, .. } => {
                    if touched(paths) && paths.iter().all(|path| allowed(path)) {
                        // The first existing file owns the diagnostic. The rest are supporting inputs.
                        let mut primary = Some(rule);
                        for &path in paths {
                            if Path::new(path).try_exists()? {
                                tasks.entry(path.into()).or_default().extend(primary.take());
                            }
                        }
                    }
                }
                Check::StubPatterns(_) | Check::PatternPaths(_) => {
                    if !patterns
                        || !allowed("noxfile.py")
                        || !Path::new("noxfile.py").try_exists()?
                    {
                        continue;
                    }
                    let paths = tree.patterns.iter().filter(|p| allowed(p));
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
                }
                Check::Workflow { configs, .. } => {
                    let paths = if scan_all(configs) {
                        &discovered
                    } else {
                        &workflows
                    };
                    let mut paths = paths.iter().filter(|path| allowed(path)).peekable();
                    if paths.peek().is_none() {
                        continue;
                    }
                    if configs == [WORKFLOWS] {
                        // Only the names of sibling workflows are needed.
                        filenames.extend(discovered.iter().cloned());
                    } else if let Some(config) = first_config(configs)? {
                        if !allowed(config) {
                            continue;
                        }
                        tasks.entry(config.into()).or_default();
                    }
                    for path in paths {
                        tasks.entry(path.clone()).or_default().push(rule);
                    }
                }
                Check::ProjectDocs {
                    metadata, applies, ..
                } => {
                    if !allowed(metadata) || !Path::new(metadata).try_exists()? {
                        continue;
                    }
                    let mut active = false;
                    for path in &tree.docs {
                        if applies(path)
                            && allowed(path)
                            && (selected(metadata) || tree.markdown.contains(path))
                        {
                            tasks.entry(path.clone()).or_default().push(rule);
                            active = true;
                        }
                    }
                    if active {
                        tasks.entry(metadata.into()).or_default();
                    }
                }
            }
        }
        Ok(Self {
            settings,
            tasks,
            filenames,
        })
    }

    pub fn report(&self) -> Report {
        let mut inputs: Vec<_> = self.tasks.keys().chain(&self.filenames).cloned().collect();
        inputs.sort_unstable();
        inputs.dedup();
        Report {
            schema_version: 1,
            version: env!("MQT_CHECKS_VERSION"),
            selected: self.settings.rules.iter().map(|r| r.code).collect(),
            inputs,
            diagnostics: vec![],
            skipped: vec![],
            changed: vec![],
        }
    }

    pub fn run(&self) -> Result<(Report, Sources)> {
        let mut files = Sources::new();
        let root = std::env::current_dir()?.canonicalize()?;
        for path in self.tasks.keys() {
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
        Ok((self.analyze(&files)?, files))
    }

    fn analyze(&self, files: &Sources) -> Result<Report> {
        let settings = &self.settings;
        let mut report = self.report();
        let mut inputs = Analysis::new(files, &self.filenames);
        inputs.dependencies = files
            .get(DEPENDENCIES)
            .map(|s| Dependencies::parse(s, &self.tasks[DEPENDENCIES], &mut report.skipped))
            .transpose()?;
        inputs.cmake_minimum = files
            .get(rules::CMAKE_ROOT)
            // Other checks only use CMakeLists.txt to identify a native project.
            .filter(|_| {
                self.tasks.values().flatten().any(|r| {
                    matches!(
                        r.check,
                        Check::ProjectDocs { metadata, .. } if metadata == rules::CMAKE_ROOT
                    )
                })
            })
            .map(|s| rules::cmake_minimum(s, &mut report.skipped))
            .transpose()?
            .flatten();
        let sdk = files
            .get(SETUP)
            .map(|s| {
                Sdk::parse(
                    s,
                    files.get(INSTALL).map(String::as_str),
                    &mut report.skipped,
                )
            })
            .transpose()?
            .flatten();
        let nox = || inputs.nox()?.context("Expected noxfile.py in plan");
        let mut native = Vec::new();
        for (path, rules) in &self.tasks {
            let source = &files[path];
            let release = OnceCell::new();
            let snapshot = OnceCell::new();
            let workflow = OnceCell::new();
            if rules.iter().any(|r| matches!(r.check, Check::Cpp { .. })) {
                native.push((path.as_str(), source.as_str(), rules.as_slice()));
            }
            for rule in rules {
                let found = match rule.check {
                    Check::Snapshot { run, .. } => run(cached(&snapshot, || {
                        rules::vendor::Snapshot::parse(path, files, settings)
                    })?),
                    Check::RelatedFiles { run, .. } => run(path, files),
                    Check::Workflow { run, .. } => run(
                        cached(&workflow, || {
                            Workflow::parse(source).with_context(|| path.clone())
                        })?,
                        path,
                        &inputs,
                        &mut report.skipped,
                    )?,
                    Check::Cpp { .. } => continue,
                    Check::Sdk { run, .. } => {
                        sdk.as_ref().map_or_else(Vec::new, |sdk| run(sdk, source))
                    }
                    Check::Cmake(check) => check(inputs.dependencies.as_ref().unwrap()),
                    Check::CmakeProject(check) => {
                        check(inputs.dependencies.as_ref().unwrap(), inputs.project()?)
                    }
                    Check::Markdown(check) | Check::Rst(check) => check(path, source),
                    Check::ProjectDocs { run, .. } => run(path, source, &inputs)?,
                    Check::Release(check) => {
                        check(release.get_or_init(|| Release::parse(path, source)))
                    }
                    Check::Configured { run, .. } => run(&inputs)?,
                    Check::Tool { run, .. } => run(path, inputs.toml(path)?),
                    Check::Project(check) | Check::MarkdownProject(check) => {
                        check(inputs.project()?)
                    }
                    Check::PatternPaths(check) => check(nox()?, &self.filenames, settings),
                    Check::StubPatterns(check) => check(nox()?, path, source),
                    Check::StubLayout(check) => check(nox()?, inputs.project()?, &self.filenames),
                    Check::NoxProject(check) => check(inputs.project()?, nox()?)?,
                    Check::Nox(check) => check(nox()?, inputs.project()?, &mut report.skipped),
                    Check::Script(check) => check(nox()?)?,
                };
                self.record(&mut report.diagnostics, path, rule, found)?;
            }
        }
        report.diagnostics.extend(self.check_cpp(&mut native)?);
        report
            .diagnostics
            .sort_by(|a, b| diagnostic_order(a).cmp(&diagnostic_order(b)));
        Ok(report)
    }

    fn record(
        &self,
        out: &mut Vec<Finding>,
        path: &str,
        rule: &Rule,
        found: Vec<Violation>,
    ) -> Result<()> {
        if found.is_empty() {
            return Ok(());
        }
        let severity = self
            .settings
            .severity
            .get(rule.code)
            .copied()
            .unwrap_or_default();
        for violation in found {
            ensure!(
                violation.primary.path == path,
                "Invalid finding from {}",
                rule.code
            );
            ensure!(
                violation.replacement.is_none() || rule.fix != rules::Fix::None,
                "Undeclared edit from {}",
                rule.code
            );
            out.push(Finding {
                code: rule.code,
                severity,
                message: violation.message,
                primary: violation.primary,
                related: violation.related,
                help: violation.help,
                replacement: violation.replacement,
            });
        }
        Ok(())
    }

    fn check_cpp(&self, jobs: &mut [NativeJob<'_>]) -> Result<Vec<Finding>> {
        // Start larger files first. Each worker holds at most one syntax tree.
        jobs.sort_unstable_by_key(|(_, source, _)| std::cmp::Reverse(source.len()));
        let next = AtomicUsize::new(0);
        let work = || -> Result<Vec<Finding>> {
            let mut out = Vec::new();
            let mut active = Vec::new();
            while let Some(&(path, source, rules)) = jobs.get(next.fetch_add(1, Ordering::Relaxed))
            {
                for &rule in rules {
                    if let Check::Cpp { applies, run } = rule.check
                        && applies(path, source)
                    {
                        active.push((rule, run));
                    }
                }
                if !active.is_empty()
                    && let Some(file) =
                        CppFile::parse(path, source, active.iter().map(|(rule, _)| *rule))?
                {
                    for &(rule, run) in &active {
                        self.record(&mut out, path, rule, run(&file))?;
                    }
                }
                active.clear();
            }
            Ok(out)
        };
        if jobs.len() < 2 {
            return work();
        }
        // Cap peak tree memory even on machines with many cores.
        let count = thread::available_parallelism()
            .map_or(1, usize::from)
            .min(jobs.len())
            .min(8);
        thread::scope(|scope| {
            // The caller drains the same queue even if no worker can start.
            let workers: Vec<_> = (1..count)
                .map_while(|_| thread::Builder::new().spawn_scoped(scope, work).ok())
                .collect();
            let mut out = work()?;
            for worker in workers {
                out.extend(worker.join().expect("C++ check worker failed")?);
            }
            Ok(out)
        })
    }
}

fn diagnostic_order(f: &diagnostic::Finding) -> impl Ord + '_ {
    // At a shared byte insert TOML keys, then tables, before replacing existing text.
    let path = &f.primary.path;
    let span = &f.primary.bytes;
    let insert = f
        .replacement
        .as_deref()
        .filter(|_| span.is_empty() && path.ends_with(".toml"))
        .unwrap_or_default()
        .trim_start();
    let table = insert
        .strip_prefix('[')
        .and_then(|s| s.split_once(']'))
        .map(|(name, _)| name);
    (path, span.start, !span.is_empty(), table, insert, f.code)
}
