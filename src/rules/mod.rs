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

macro_rules! rule {
    ($code:literal, $name:literal, $fix:expr, $check:expr $(,)?) => {
        $crate::rules::Rule {
            code: $code,
            name: $name,
            explanation: include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/docs/rules/",
                $code,
                ".md"
            )),
            default: true,
            fix: $fix,
            check: $check,
        }
    };
}

mod bind;
mod cache;
mod ci;
pub use ci::Workflow;
mod cmake;
pub use cmake::{
    Dependencies, PATH as DEPENDENCIES,
    sdk::{INSTALL, SETUP, Sdk},
};
pub(crate) use cmake::{ROOT as CMAKE_ROOT, cmake_minimum};
mod core;
mod coverage;
mod cpp;
pub use cpp::CppFile;
mod devcontainer;
mod docs;
pub use docs::Markdown;
mod gtest;
mod handles;
mod includes;
mod lint;
mod mlir;
mod nox;
pub use nox::NoxFile;
mod package;
pub use package::Project;
mod prek;
mod presets;
mod qdmi;
mod qiskit;
mod release;
pub use release::Release;
mod review;
mod selectors;
mod settings;
mod tools;
pub(crate) mod vendor;
mod wheel;

use crate::diagnostic::{Source, Violation, line_start};
use anyhow::{Context, Result};
use serde::Serialize;
use std::{
    cell::OnceCell,
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

pub const RULES: &[Rule] = &[
    bind::DEPENDENCY,
    bind::MODULES,
    bind::COLLISION,
    bind::COVERAGE,
    bind::patterns::SHADOWED,
    bind::OUTPUT,
    bind::patterns::MISSING,
    ci::TY_HOOK,
    ci::VERSION,
    ci::STUBS,
    ci::sessions::FORMAT,
    ci::sessions::MISSING,
    ci::filters::FORMAT,
    ci::filters::MISSING,
    ci::gates::CONDITION,
    ci::gates::EXCEPTIONS,
    ci::presets::MISSING,
    ci::notes::CHANGELOG,
    ci::notes::GUIDE,
    ci::docs::PUBLISH,
    ci::docs::BUILD,
    ci::defaults::REDUNDANT,
    ci::SELECTOR,
    ci::artifacts::RULE,
    cmake::MINIMUM,
    cmake::VERSION,
    presets::DOCUMENTED,
    docs::minimum::CMAKE,
    presets::REQUIRED,
    presets::execution::NONEMPTY,
    presets::execution::RETRY,
    core::REQUIREMENTS,
    core::EXCLUSION,
    cmake::CORE,
    cmake::sdk::SERIES,
    cmake::sdk::DEFAULT,
    cmake::sdk::CONTAINER,
    cpp::BLANKET,
    cpp::SPACING,
    cpp::DOC_COMMENT,
    includes::PARENT,
    includes::TEST,
    cpp::BLOCK,
    cpp::COMMAND,
    cpp::BRIEF,
    gtest::COMPARISON,
    docs::WAIVER,
    docs::RULE,
    docs::install::QUOTES,
    docs::install::MISSING,
    docs::minimum::PYTHON,
    docs::BADGE,
    docs::readme::RULE,
    docs::RST,
    docs::install::SELECTOR,
    lint::RUFF,
    lint::TY,
    lint::DOCSTRINGS,
    lint::PREVIEW,
    lint::namespace::RULE,
    mlir::VERIFY,
    handles::CONST,
    handles::MODULE,
    mlir::MIRROR,
    handles::PRESENT,
    nox::RULE,
    nox::script::DEPENDENCY,
    nox::SPELLING,
    nox::script::VERSIONS,
    nox::SEQUENCE,
    nox::SELECTOR,
    nox::PYTEST_COV,
    nox::matrix::VERSION,
    package::MISSING,
    package::SPELLING,
    package::INVALID,
    package::DUPLICATE,
    package::CYCLE,
    package::EXTRA,
    package::CLASSIFIER,
    devcontainer::UV,
    coverage::OPTIONS,
    package::UV,
    tools::DEPENDENCIES,
    package::LICENSE,
    coverage::EXCLUSIONS,
    cache::NATIVE,
    docs::urls::DOCUMENTATION,
    docs::urls::CHANGELOG,
    cache::DIRECTORY,
    wheel::WHEEL_PROJECT,
    wheel::TEST_GROUPS,
    prek::MISSING,
    prek::FILTERED,
    prek::ruff::ORDER,
    prek::ty::SELECTOR,
    prek::ty::FILENAMES,
    prek::rumdl::RULE,
    prek::project::RULE,
    prek::minimum::RULE,
    prek::standard::CONFLICT,
    prek::standard::WHITESPACE,
    prek::ruff::DEFAULTS,
    qdmi::ANCHOR,
    qdmi::LAYOUT,
    qdmi::OVERLAP,
    includes::QISKIT,
    qiskit::RELEASE,
    qiskit::DUPLICATE,
    qiskit::RANGE,
    includes::ORDER,
    release::TARGET,
    release::PULL_REQUESTS,
    release::CONTRIBUTORS,
    release::EMPHASIS,
    release::PR_PATH,
    release::SINGLE_TAG,
    cmake::renovate::ANNOTATION,
    cmake::renovate::REPOSITORY,
    review::RENOVATE,
    review::TYPOS,
    vendor::VERSION,
    vendor::MEMBERS,
    vendor::HASHES,
];

#[derive(Serialize)]
pub struct Rule {
    pub code: &'static str,
    pub name: &'static str,
    pub explanation: &'static str,
    pub default: bool,
    pub fix: Fix,
    #[serde(skip)]
    pub check: Check,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fix {
    None,
    Safe,
    Migration,
}

impl std::fmt::Display for Fix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::None => "Diagnostic only",
            Self::Safe => "Safe fix",
            Self::Migration => "Opt-in migration",
        })
    }
}

impl crate::diagnostic::Finding {
    pub fn fix(&self) -> Fix {
        if self.replacement.is_none() {
            return Fix::None;
        }
        Rule::by_code(self.code).unwrap().fix
    }
}

pub struct Analysis<'a> {
    pub files: &'a crate::Sources,
    pub filenames: &'a BTreeSet<String>,
    pub(crate) cmake_minimum: Option<&'a str>,
    pub(crate) dependencies: Option<Dependencies<'a>>,
    toml: BTreeMap<&'a str, OnceCell<Project<'a>>>,
    nox: OnceCell<NoxFile<'a>>,
    hooks: OnceCell<prek::Hooks>,
    presets: OnceCell<presets::Presets>,
}

impl<'a> Analysis<'a> {
    pub fn new(files: &'a crate::Sources, filenames: &'a BTreeSet<String>) -> Self {
        Self {
            files,
            filenames,
            cmake_minimum: None,
            dependencies: None,
            toml: files
                .keys()
                .filter(|p| p.ends_with(".toml"))
                .map(String::as_str)
                // Nox can run without a pyproject.toml and still needs an empty group table.
                .chain([package::PATH])
                .map(|path| (path, OnceCell::new()))
                .collect(),
            nox: Default::default(),
            hooks: Default::default(),
            presets: Default::default(),
        }
    }

    pub(crate) fn project(&self) -> Result<&Project<'a>> {
        self.toml(package::PATH)
    }

    pub(crate) fn toml(&self, path: &str) -> Result<&Project<'a>> {
        let (&path, slot) = self
            .toml
            .get_key_value(path)
            .with_context(|| format!("Expected {path} in plan"))?;
        crate::cached(slot, || {
            let source = self.files.get(path).map_or("", String::as_str);
            Project::parse(path, source).with_context(|| path.to_owned())
        })
    }

    pub(super) fn first_toml(&self, paths: &[&str]) -> Result<Option<&Project<'a>>> {
        paths
            .iter()
            .find(|&&path| self.files.contains_key(path))
            .map(|path| self.toml(path))
            .transpose()
    }

    pub fn nox(&self) -> Result<Option<&NoxFile<'a>>> {
        self.files
            .get("noxfile.py")
            .map(|source| crate::cached(&self.nox, || NoxFile::parse(source)))
            .transpose()
    }
}

type NoxCheck = fn(&NoxFile, &Analysis, &mut dyn FnMut(String, String)) -> Result<Vec<Violation>>;

type WorkflowCheck = fn(&Workflow, &Source, &Analysis, &mut Vec<String>) -> Result<Vec<Violation>>;

pub enum Check {
    Snapshot {
        contents: bool,
        run: fn(&vendor::Snapshot) -> Vec<Violation>,
    },
    RelatedFiles {
        paths: &'static [&'static str],
        run: fn(&str, &crate::Sources) -> Vec<Violation>,
    },
    Workflow {
        configs: &'static [&'static str],
        run: WorkflowCheck,
    },
    Configured {
        primary: &'static [&'static str],
        configs: &'static [&'static str],
        run: fn(&Source, &Analysis) -> Result<Vec<Violation>>,
    },
    Cpp {
        /// Number of bytes to parse, or None to skip this check.
        input_end: fn(&str, &str) -> Option<usize>,
        run: fn(&CppFile) -> Vec<Violation>,
    },
    Sdk {
        target: &'static str,
        run: fn(&Sdk, &str) -> Vec<Violation>,
    },
    Cmake(fn(&Dependencies) -> Vec<Violation>),
    CmakeProject(fn(&Dependencies, &Project) -> Vec<Violation>),
    Release(fn(&Release) -> Vec<Violation>),
    Markdown(fn(&Markdown) -> Vec<Violation>),
    ProjectDocs {
        applies: fn(&str) -> bool,
        metadata: &'static str,
        run: fn(&Markdown, &Analysis) -> Result<Vec<Violation>>,
    },
    Rst(fn(&Source) -> Vec<Violation>),
    MarkdownProject(fn(&Project) -> Vec<Violation>),
    Tool {
        configs: &'static [&'static str],
        run: fn(&Project) -> Vec<Violation>,
    },
    Project(fn(&Project) -> Vec<Violation>),
    PatternPaths(fn(&NoxFile, &BTreeSet<String>, &crate::config::Settings) -> Vec<Violation>),
    StubPatterns(fn(&NoxFile, &str, &str) -> Vec<Violation>),
    StubLayout(fn(&NoxFile, &Project, &BTreeSet<String>) -> Vec<Violation>),
    NoxProject(fn(&Project, &NoxFile) -> Result<Vec<Violation>>),
    Nox(NoxCheck),
    Script(fn(&NoxFile) -> Result<Vec<Violation>>),
}

impl Rule {
    pub(crate) fn by_code(code: &str) -> Option<&'static Self> {
        RULES
            .binary_search_by_key(&code, |r| r.code)
            .ok()
            .map(|index| &RULES[index])
    }

    pub fn matches(&self, selector: &str) -> bool {
        selector.eq_ignore_ascii_case("ALL")
            || self.code == selector
            || self.code.trim_end_matches(char::is_numeric) == selector
    }
}

fn numeric_version(text: &str) -> Option<[u32; 4]> {
    let mut parts = [0; 4];
    for (i, part) in text.split('.').enumerate() {
        if !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *parts.get_mut(i)? = part.parse().ok()?;
    }
    Some(parts)
}

fn version_triplet(tag: &str) -> Option<(u32, u32, u32)> {
    let [major, minor, patch, _] = numeric_version(tag)?;
    (tag.matches('.').count() == 2).then_some((major, minor, patch))
}

fn newline(source: &str) -> &str {
    if source
        .split_once('\n')
        .is_some_and(|(first, _)| first.ends_with('\r'))
    {
        "\r\n"
    } else {
        "\n"
    }
}

fn setting_line(source: &str, span: &Range<usize>, key: &str) -> Option<Range<usize>> {
    let start = line_start(&source[..span.start]);
    let end = source[span.end..]
        .find('\n')
        .map_or(source.len(), |i| span.end + i + 1);
    let name = source[start..span.start]
        .trim()
        .strip_suffix([':', '='])?
        .trim_end();
    (unquote(name) == Some(key)
        && !source[span.clone()].contains(['\r', '\n'])
        && source[span.end..end].trim().is_empty())
    .then_some(start..end)
}

/// Keep the original argument bytes for source edits.
fn unquote(raw: &str) -> Option<&str> {
    match raw.chars().next()? {
        q @ ('\'' | '"') => raw.strip_prefix(q)?.strip_suffix(q),
        _ => Some(raw),
    }
}

/// Locate each literal candidate in the parsed prefix without walking unrelated subtrees.
fn nodes_at<'a>(
    tree: &'a tree_sitter::Tree,
    source: &'a str,
    marker: &'static str,
) -> impl Iterator<Item = (usize, tree_sitter::Node<'a>)> {
    let root = tree.root_node();
    source[..root.end_byte()]
        .match_indices(marker)
        .filter_map(move |(start, _)| {
            root.named_descendant_for_byte_range(start, start + marker.len())
                .map(|n| (start, n))
        })
}

fn nodes(tree: &tree_sitter::Tree) -> impl Iterator<Item = tree_sitter::Node<'_>> {
    subtree(tree.root_node())
}

fn subtree(root: tree_sitter::Node) -> impl Iterator<Item = tree_sitter::Node> {
    let mut cursor = root.walk();
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        let current = cursor.node();
        if !cursor.goto_first_child() {
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    done = true;
                    break;
                }
            }
        }
        Some(current)
    })
}
