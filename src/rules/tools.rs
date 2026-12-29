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

use super::{
    Check, Fix, Project, Rule, lint, numeric_version,
    package::{PATH, canonical, distribution, meets_minimum, release_line, specifier},
    unquote,
};
use crate::diagnostic::{Finding, Source};
use std::ops::Range;

pub const DEPENDENCIES: Rule = rule!(
    "PKG111",
    "development-tool-minimum",
    Fix::Migration,
    Check::Project(check),
);

pub(super) const PREK: &str = "0.6.0";
const PYTEST: &str = "9.2";
pub(super) const PYTEST_COV: &str = "7.1";

// Limit the policy to development tools. SDKs need to cover supported runtime versions.
fn floor(name: &str) -> Option<&'static str> {
    Some(match name {
        "breathe" => "5.1",
        "coverage" => "7.17",
        "furo" => "2025.12.19",
        "ipykernel" => "7.4",
        "myst-nb" => "1.4",
        "myst-parser" => "5.2",
        "nox" => "2026.10.20",
        "pre-commit" => "4.7",
        "prek" => PREK.strip_suffix(".0").unwrap_or(PREK),
        "pytest" => PYTEST,
        "pytest-console-scripts" => "1.4.1",
        "pytest-cov" => PYTEST_COV,
        "pytest-mock" => "3.17",
        "pytest-xdist" => "3.9",
        "sphinx" => "9.0.4",
        "sphinx-autoapi" => "3.9",
        "sphinx-autodoc-typehints" => "3.17",
        "sphinx-copybutton" => "0.5.2",
        "sphinx-design" => "0.8",
        "sphinx-hoverxref" => "1.4.2",
        "sphinx-inline-tabs" => "2025.12.21.14",
        "sphinx-llm" => "1.1",
        "sphinxcontrib-bibtex" => "2.7",
        "sphinxcontrib-rust" => "1.3",
        "sphinxext-opengraph" => "0.13",
        _ => return None,
    })
}

fn check(project: &Project) -> Vec<Finding> {
    let file = Source::new(PATH, project.doc.raw());
    project
        .get(&["dependency-groups"])
        .and_then(|v| v.as_table_like())
        .into_iter()
        .flat_map(|groups| groups.iter())
        .filter_map(|(_, group)| group.as_array())
        .flatten()
        .filter_map(|entry| {
            let text = entry.as_str()?.trim();
            let package = distribution(text);
            let name = canonical(package);
            let minimum = floor(&name)?;
            let spec = text[package.len()..].trim_start();
            outdated(&DEPENDENCIES, &file, entry.span()?, &name, spec, minimum)
        })
        .chain(pytest(project, &file))
        .collect()
}

fn pytest(project: &Project, file: &Source) -> Option<Finding> {
    let section = project.get(&["tool", "pytest"])?;
    let legacy = section.get("ini_options");
    let (range, replacement) = if let Some(value) = legacy.unwrap_or(section).get("minversion") {
        if numeric_version(value.as_str()?)? >= numeric_version(PYTEST)? {
            return None;
        }
        let span = value.span()?;
        if project.literal(value.as_value()?).is_some() {
            (span.start + 1..span.end - 1, Some(PYTEST.to_owned()))
        } else {
            (span, None)
        }
    } else {
        lint::missing(
            PATH,
            project,
            "pytest",
            legacy.map(|_| "ini_options"),
            &format!("minversion = \"{PYTEST}\""),
        )?
    };
    Some(Finding {
        code: DEPENDENCIES.code,
        severity: Default::default(),
        message: format!("Direct pytest runs do not require pytest {PYTEST} or newer"),
        primary: file.span(range),
        related: None,
        help: format!("Set `minversion` to `\"{PYTEST}\"` or newer"),
        replacement,
    })
}

pub(super) fn outdated(
    rule: &Rule,
    file: &Source,
    range: Range<usize>,
    name: &str,
    spec: &str,
    minimum: &str,
) -> Option<Finding> {
    let bounds = spec.split(';').next()?.trim();
    let bounds = if bounds.starts_with('[') {
        bounds.split_once(']')?.1.trim()
    } else {
        bounds
    };
    if meets_minimum(bounds, minimum) {
        return None;
    }
    let edit = || {
        if spec.contains([';', '@']) {
            return None;
        }
        let text = unquote(&file.text[range.clone()])?;
        if specifier(text, name) != Some(spec) {
            return None;
        }
        let next = if bounds.is_empty()
            || bounds
                .strip_prefix(">=")
                .and_then(|v| numeric_version(v.trim()))
                .is_some()
        {
            format!(">={minimum}")
        } else if bounds.starts_with("~=")
            && release_line(bounds)?.split('.').next() == minimum.split('.').next()
        {
            let [major, minor, patch, 0] = numeric_version(minimum)? else {
                return None;
            };
            format!("~={major}.{minor}.{patch}")
        } else {
            return None;
        };
        let end = range.start + 1 + text.trim_end().len();
        Some((end - bounds.len()..end, next))
    };
    let (at, replacement) = edit().unzip();
    Some(Finding {
        code: rule.code,
        severity: Default::default(),
        message: format!("Require {name} {minimum} or newer"),
        primary: file.span(at.unwrap_or(range)),
        related: None,
        help: format!(
            "Set a lower bound of at least `{name}>={minimum}` and refresh the environment"
        ),
        replacement,
    })
}
