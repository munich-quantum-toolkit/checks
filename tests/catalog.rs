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

use mqt_checks::rules::{
    Analysis, Check, CppFile, Dependencies, Fix, NoxFile, Project, RULES, Workflow,
};
use std::collections::BTreeSet;

fn example<'a>(page: &'a str, language: &str) -> &'a str {
    let (_, body) = page
        .split_once(&format!("```{language}\n"))
        .expect("missing example");
    body.split_once("```").expect("unclosed example").0
}

/// Every published example is both a positive fixture and a counterexample.
#[test]
fn rule_pages_match_the_executable() {
    let mut codes = BTreeSet::new();
    let mut names = BTreeSet::new();
    for rule in RULES {
        assert!(codes.insert(rule.code) && names.insert(rule.name));
        assert!(
            rule.explanation
                .starts_with(&format!("# {} · {}\n", rule.code, rule.name))
        );
        let (before, after) = rule.explanation.split_once("\n## Correction\n").unwrap();
        let language = match rule.check {
            Check::Workflow { .. } => "yaml",
            Check::Cmake(_) => "cmake",
            Check::Cpp { .. } => "cpp",
            Check::Markdown(_) | Check::Release(_) => "markdown",
            Check::Nox(_) | Check::Script(_) => "python",
            Check::Project(_)
            | Check::RstPolicy(_)
            | Check::NoxProject(_)
            | Check::Review { .. } => "toml",
        };
        let check = |input: &str| match rule.check {
            Check::Workflow { run, .. } => {
                let path = ".github/workflows/ci.yml";
                let files = [(path.to_string(), input.to_string())].into();
                let mut skipped = vec![];
                let result = run(
                    &Workflow::parse(input).unwrap(),
                    path,
                    &Analysis::new(&files),
                    &mut skipped,
                )
                .unwrap();
                assert!(skipped.is_empty());
                result
            }
            Check::Cpp { applies, run } => {
                if applies(input) {
                    run(&CppFile::parse("src/example.cpp", input).unwrap())
                } else {
                    vec![]
                }
            }
            Check::Cmake(run) => {
                let mut skipped = vec![];
                let result = run(&Dependencies::parse(input, &mut skipped).unwrap());
                assert!(skipped.is_empty());
                result
            }
            Check::Release(run) => run(
                "CHANGELOG.md",
                input,
                pulldown_cmark::Parser::new(input).reference_definitions(),
            ),
            Check::Markdown(run) => run("example.md", input),
            Check::RstPolicy(run) => run(&Project::parse(input).unwrap(), "docs/api.rst"),
            Check::Project(run) => run(&Project::parse(input).unwrap()),
            Check::Script(run) => run(&NoxFile::parse(input).unwrap()).unwrap(),
            Check::Review { run, .. } => {
                let files = [("pyproject.toml".into(), input.into())].into();
                run(&Project::parse(input).unwrap(), &Analysis::new(&files)).unwrap()
            }
            Check::NoxProject(run) => run(
                &Project::parse(input).unwrap(),
                &NoxFile::parse(example(before, "python")).unwrap(),
            ),
            Check::Nox(run) => {
                let mut skipped = vec![];
                let result = run(
                    &NoxFile::parse(input).unwrap(),
                    &Project::parse(example(before, "toml")).unwrap(),
                    &mut skipped,
                );
                assert!(skipped.is_empty());
                result
            }
        };
        let input = example(before, language);
        let expected = example(after, language);
        let found = check(input);
        assert_eq!(found.len(), 1, "{}", rule.code);
        assert_eq!(found[0].code, rule.code);
        assert!(check(expected).is_empty(), "{}", rule.code);
        match rule.fix {
            Fix::None => assert!(found[0].replacement.is_none()),
            Fix::Safe | Fix::Migration => {
                let mut fixed = input.to_owned();
                fixed.replace_range(
                    found[0].primary.bytes.clone(),
                    found[0].replacement.as_ref().unwrap(),
                );
                assert_eq!(fixed, expected);
            }
        }
    }
}

#[test]
fn each_rule_has_one_attributed_changelog_entry() {
    let changelog = include_str!("../CHANGELOG.md");
    for rule in RULES {
        let policy = match rule.fix {
            Fix::None => "Diagnostic only",
            Fix::Safe => "Safe fix",
            Fix::Migration => "Opt-in migration",
        };
        let prefix = format!("**[{}]** · `{}` · {policy}", rule.code, rule.name);
        let entries = changelog
            .split("\n### New rules\n")
            .skip(1)
            .flat_map(|section| section.split("\n#").next().unwrap().split("\n- "))
            .filter(|entry| entry.starts_with(&prefix))
            .collect::<Vec<_>>();
        assert_eq!(entries.len(), 1, "{prefix}");
        assert!(
            entries[0].contains("([**@"),
            "Missing author for {}",
            rule.code
        );
        assert!(changelog.contains(&format!("[{0}]: docs/rules/{0}.md", rule.code)));
    }
}
