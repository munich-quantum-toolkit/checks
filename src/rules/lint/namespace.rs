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

use super::{Check, Finding, Fix, PATH, Project, RUFF_CONFIGS, Rule, Span, missing};
use crate::rules::{
    Analysis,
    package::{module_name, valid_name},
};
use anyhow::Result;

pub const RULE: Rule = rule!(
    "LINT105",
    "ruff-namespace-directory",
    Fix::Migration,
    Check::Configured {
        primary: RUFF_CONFIGS,
        configs: &[PATH],
        run,
    },
);

fn run(inputs: &Analysis) -> Result<Vec<Finding>> {
    let Some(&path) = RUFF_CONFIGS.iter().find(|p| inputs.files.contains_key(**p)) else {
        return Ok(vec![]);
    };
    Ok(check(path, inputs.toml(path)?, inputs.project()?)
        .into_iter()
        .collect())
}

fn relative(dir: &str) -> &str {
    dir.strip_prefix("./").unwrap_or(dir).trim_end_matches('/')
}

fn module_dir(config: &toml_edit::Item, name: &str, root: &str) -> Option<String> {
    let module = config.get("module-name")?.as_str()?;
    if !module_name(module) || module.split_once('.')?.0 != name || root.starts_with('/') {
        return None;
    }
    Some(match relative(root) {
        "" | "." => name.to_owned(),
        dir => format!("{dir}/{name}"),
    })
}

fn directory(project: &Project, name: &str) -> Option<String> {
    let target = match project.get(&["build-system", "build-backend"])?.as_str()? {
        "scikit_build_core.build" => {
            let packages = project
                .get(&["tool", "scikit-build", "wheel", "packages"])?
                .as_array()?;
            let mut paths = packages
                .iter()
                .filter_map(|v| v.as_str())
                .map(relative)
                .filter(|p| p.rsplit('/').next() == Some(name));
            let path = paths.next()?;
            if paths.next().is_some() {
                return None;
            }
            path.to_owned()
        }
        "uv_build" => {
            let config = project.get(&["tool", "uv", "build-backend"])?;
            let root = config
                .get("module-root")
                .map_or(Some("src"), |v| v.as_str())?;
            module_dir(config, name, root)?
        }
        "maturin" => {
            let config = project.get(&["tool", "maturin"])?;
            module_dir(config, name, config.get("python-source")?.as_str()?)?
        }
        _ => return None,
    };
    target
        .split('/')
        .all(|part| valid_name(part) || module_name(part))
        .then_some(target)
}

fn check(path: &str, config: &Project, project: &Project) -> Option<Finding> {
    let namespaces = project.get(&["project", "import-namespaces"])?.as_array()?;
    // Ruff includes descendants, so one top-level directory covers nested namespaces.
    let mut roots = namespaces
        .iter()
        .filter(|v| v.as_str().is_some_and(|s| !s.contains('.')));
    let namespace = roots.next()?;
    let name = namespace.as_str()?.split(';').next()?.trim();
    if !module_name(name) || roots.next().is_some() {
        return None;
    }
    let target = directory(project, name)?;
    let source = config.doc.raw();
    let ruff = config.tool_config(path, "ruff");
    let (range, replacement) = if let Some(setting) = ruff.and_then(|r| r.get("namespace-packages"))
    {
        let list = setting.as_array()?;
        let mut bare = None;
        for value in list {
            let dir = relative(value.as_str()?);
            if dir == "."
                || dir.contains(['*', '?', '['])
                || std::path::Path::new(&target).starts_with(dir)
            {
                return None;
            }
            if dir == name {
                bare = Some(value);
            }
        }
        if let Some(value) = bare {
            let span = value.span()?;
            if config.literal(value).is_some() {
                (span.start + 1..span.end - 1, Some(target.clone()))
            } else {
                (span, None)
            }
        } else {
            config
                .insert_items(list, None, &[format!("\"{target}\"")])
                .map_or((list.span()?, None), |(range, text)| (range, Some(text)))
        }
    } else {
        if ruff.is_some_and(|r| r.get("extend").is_some()) {
            return None;
        }
        missing(
            path,
            config,
            "ruff",
            None,
            &format!("namespace-packages = [ \"{target}\" ]"),
        )?
    };
    Some(Finding {
        code: RULE.code,
        severity: Default::default(),
        message: format!("Ruff does not recognize the `{name}` namespace in `{target}`"),
        primary: Span::new(path, source, range),
        related: Some(Span::new(PATH, project.doc.raw(), namespace.span()?)),
        help: format!("Add `{target}` to `namespace-packages` and review `ruff check --no-fix`"),
        replacement,
    })
}
