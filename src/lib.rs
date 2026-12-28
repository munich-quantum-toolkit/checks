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

fn discover(path: &Path, parents: bool, mut visit: impl FnMut(&Path) -> Result<()>) -> Result<()> {
    let walker = ignore::WalkBuilder::new(path)
        .hidden(false)
        .git_global(false)
        .parents(parents)
        .filter_entry(|e| {
            !matches!(
                e.file_name().to_str(),
                Some(".git" | "target" | ".venv" | "vendor" | "build" | "node_modules")
            )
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

fn collect_paths(path: &Path, extension: &str, files: &mut BTreeSet<String>) -> Result<()> {
    if !path.is_dir() || path.is_symlink() {
        return Ok(());
    }
    discover(path, true, |file| {
        if file.extension().is_some_and(|s| s == extension) {
            files.insert(relative(file)?);
        }
        Ok(())
    })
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
        let mut markdown = BTreeSet::new();
        let mut project_docs = BTreeSet::new();
        let mut cpp = BTreeSet::new();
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
            .any(|r| matches!(r.check, Check::Markdown(_) | Check::ProjectDocs(_)));
        let wants_cpp = settings
            .rules
            .iter()
            .any(|r| matches!(r.check, Check::Cpp { .. }));
        let mut add_source = |path: &Path| {
            if wants_docs && path.extension().is_some_and(|s| s == "md") {
                markdown.insert(relative(path)?);
            } else if wants_cpp && CppFile::supports(path) {
                cpp.insert(relative(path)?);
            }
            Ok(())
        };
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
            if workflow(Path::new(&name)) {
                workflows.insert(name.clone());
            } else {
                requested.insert(name.clone());
            }
            if wants_rst && rst_source(&name) && path.is_file() && !path.is_symlink() {
                rst.insert(name);
            } else if (wants_docs || wants_cpp || wants_rst) && path.is_dir() {
                if wants_docs || wants_cpp {
                    discover(path, false, &mut add_source)?;
                }
                if wants_rst && matches!(name.split('/').next(), Some("docs" | "doc")) {
                    collect_paths(path, "rst", &mut rst)?;
                }
            } else {
                add_source(path)?;
            }
        }
        let root = requested.contains("") || requested.contains("mqt-checks.toml");
        rules::vendor::plan(settings, &requested, root, &mut tasks)?;
        let project = root || requested.contains("pyproject.toml");
        let cmake = root || requested.contains("cmake") || requested.contains(DEPENDENCIES);
        if wants_rst && project {
            for dir in [Path::new("docs"), Path::new("doc")] {
                collect_paths(dir, "rst", &mut rst)?;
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
        let mut filenames = BTreeSet::new();
        let mut patterns = None;
        for &rule in &settings.rules {
            let paths = match rule.check {
                Check::Snapshot { .. } => continue,
                Check::Workflow { configs, .. } if scan_all(configs) => &discovered,
                Check::Workflow { .. } => &workflows,
                Check::Markdown(_) => &markdown,
                Check::ProjectDocs(_) => {
                    let metadata = "pyproject.toml";
                    if !settings.allows(rule, metadata) || !Path::new(metadata).try_exists()? {
                        continue;
                    }
                    if project && !requested.contains("") {
                        for dir in ["docs", "doc"] {
                            collect_paths(Path::new(dir), "md", &mut project_docs)?;
                        }
                        if Path::new("README.md").try_exists()? {
                            project_docs.insert("README.md".into());
                        }
                    } else {
                        project_docs.extend(
                            markdown
                                .iter()
                                .filter(|p| {
                                    *p == "README.md"
                                        || p.starts_with("docs/")
                                        || p.starts_with("doc/")
                                })
                                .cloned(),
                        );
                    }
                    &project_docs
                }
                Check::Cpp { .. } => &cpp,
                Check::Release(_) => &releases,
                Check::RstPolicy(_) => {
                    let path = "pyproject.toml";
                    if settings.allows(rule, path)
                        && let Some(example) = rst
                            .iter()
                            .find(|f| rst_source(f) && settings.allows(rule, f))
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
                    let script = "noxfile.py";
                    let all = root || requested.contains(script);
                    let dir = Path::new("bindings");
                    if !(all || in_tree("bindings", "txt"))
                        || !settings.allows(rule, script)
                        || !Path::new(script).try_exists()?
                    {
                        continue;
                    }
                    if patterns.is_none() {
                        let mut paths = BTreeSet::new();
                        collect_paths(dir, "txt", &mut paths)?;
                        paths.retain(|p| !p.ends_with("/CMakeLists.txt"));
                        patterns = Some(paths);
                    }
                    let paths = patterns
                        .iter()
                        .flatten()
                        .filter(|p| settings.allows(rule, p));
                    if matches!(rule.check, Check::PatternPaths(_)) {
                        filenames.extend(paths.cloned());
                        tasks.entry(script.into()).or_default().push(rule);
                    } else {
                        for path in paths {
                            if all || requested.iter().any(|p| Path::new(path).starts_with(p)) {
                                tasks.entry(script.into()).or_default();
                                tasks.entry(path.clone()).or_default().push(rule);
                            }
                        }
                    }
                    continue;
                }
                Check::NoxProject(_) | Check::StubLayout(_) => {
                    let layout = matches!(rule.check, Check::StubLayout(_));
                    if (project
                        || requested.contains("noxfile.py")
                        || (layout && in_tree("python", "pyi")))
                        && settings.allows(rule, "pyproject.toml")
                        && settings.allows(rule, "noxfile.py")
                        && Path::new("pyproject.toml").try_exists()?
                        && Path::new("noxfile.py").try_exists()?
                    {
                        let (primary, related) = if layout {
                            collect_paths(Path::new("python"), "pyi", &mut filenames)?;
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
                if settings.allows(rule, path) {
                    tasks.entry(path.clone()).or_default().push(rule);
                    active = true;
                }
            }
            if active && matches!(rule.check, Check::ProjectDocs(_)) {
                tasks.entry("pyproject.toml".into()).or_default();
            }
            if active
                && let Check::Workflow { configs, .. } = rule.check
                && let Some(config) = first_config(configs)?
            {
                tasks.entry(config.into()).or_default();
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
        let dependencies = files
            .get(DEPENDENCIES)
            .map(|s| {
                let all = self.tasks[DEPENDENCIES]
                    .iter()
                    .any(|r| matches!(r.check, Check::Cmake(_)));
                Dependencies::parse(s, all, &mut report.skipped)
            })
            .transpose()?;
        let sdk = files
            .get(SETUP)
            .map(|s| Sdk::parse(s, &mut report.skipped))
            .transpose()?
            .flatten();
        let inputs = Analysis::new(files);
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
                    Check::Cmake(check) => check(dependencies.as_ref().unwrap()),
                    Check::CmakeProject(check) => {
                        check(dependencies.as_ref().unwrap(), inputs.project()?)
                    }
                    Check::Markdown(check) => check(path, source),
                    Check::ProjectDocs(check) => check(path, source, inputs.project()?),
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
