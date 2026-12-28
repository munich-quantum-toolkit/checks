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

use super::{Check, Fix, Rule, Version, argument, commands};
use crate::diagnostic::{Finding, Span};
use anyhow::Result;
use pulldown_cmark::{Event, Options, Parser, Tag};
use regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;
use tree_sitter::Tree;

pub const SETUP: &str = "cmake/SetupMLIR.cmake";
const GUIDE: &str = "docs/installation.md";

pub const SERIES: Rule = Rule {
    code: "CORE104",
    name: "mlir-sdk-series",
    explanation: include_str!("../../../docs/rules/CORE104.md"),
    default: false,
    fix: Fix::None,
    check: Check::Sdk {
        target: SETUP,
        run: |sdk, _| {
            if sdk.compatible() {
                return vec![];
            }
            vec![Finding {
                code: SERIES.code,
                severity: Default::default(),
                primary: sdk.pin(),
                related: Some(Span::new(SETUP, sdk.source, sdk.series.range.clone())),
                message: format!(
                    "SDK {} is outside the required MLIR {} series",
                    sdk.version.text, sdk.series.text
                ),
                help: "Choose an SDK from the required series or update the series with the SDK"
                    .into(),
                replacement: None,
            }]
        },
    },
};

pub const DEFAULT: Rule = Rule {
    code: "CORE105",
    name: "documented-mlir-sdk",
    explanation: include_str!("../../../docs/rules/CORE105.md"),
    default: false,
    fix: Fix::Safe,
    check: Check::Sdk {
        target: GUIDE,
        run: documented,
    },
};

pub struct Sdk<'a> {
    source: &'a str,
    installer: Option<Range<usize>>,
    series: Version<'a>,
    version: Version<'a>,
}

impl<'a> Sdk<'a> {
    pub fn parse(source: &'a str, skipped: &mut Vec<String>) -> Result<Option<Self>> {
        let Some(tree) = super::parse(source, SETUP, skipped)? else {
            return Ok(None);
        };
        let (Some(version), Some(series)) = (
            setting(&tree, source, "MQT_CORE_MLIR_VERSION", 3),
            setting(&tree, source, "MQT_MLIR_MIN_VERSION", 2),
        ) else {
            return Ok(None);
        };
        Ok(Some(Self {
            source,
            series,
            version,
            installer: installer(&tree, source),
        }))
    }

    fn compatible(&self) -> bool {
        self.version.parts[..2] == self.series.parts[..2]
    }

    fn pin(&self) -> Span {
        Span::new(SETUP, self.source, self.version.range.clone())
    }
}

fn setting<'a>(tree: &Tree, source: &'a str, key: &str, components: usize) -> Option<Version<'a>> {
    let mut result = None;
    for (name, command, list) in commands(tree, source) {
        if !name.eq_ignore_ascii_case("set") && !name.eq_ignore_ascii_case("unset") {
            continue;
        }
        let mut cursor = list.walk();
        let mut args = list
            .named_children(&mut cursor)
            .filter(|n| n.kind() == "argument");
        if !args.next().is_some_and(|n| argument(source, n) == key) {
            continue;
        }
        if result.is_some()
            || !name.eq_ignore_ascii_case("set")
            || command.parent()? != tree.root_node()
        {
            return None;
        }
        let value = Version::parse(source, args.next()?, false)?;
        if value.text.split('.').count() != components
            || argument(source, args.next()?) != "CACHE"
            || argument(source, args.next()?) != "STRING"
            || args.next().is_none()
            || args.next().is_some_and(|n| argument(source, n) != "FORCE")
            || args.next().is_some()
        {
            return None;
        }
        result = Some(value);
    }
    result
}

fn documented(sdk: &Sdk, source: &str) -> Vec<Finding> {
    if !sdk.compatible() || !source.contains("MQT_CORE_MLIR_VERSION") {
        return vec![];
    }
    static ROW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^\s*\|?\s*`MQT_CORE_MLIR_VERSION`\s*\|\s*`([0-9]+\.[0-9]+\.[0-9]+)`\s*(?:\||$)",
        )
        .unwrap()
    });
    let mut defaults = false;
    let mut found = None;
    for (event, range) in Parser::new_ext(source, Options::ENABLE_TABLES).into_offset_iter() {
        match event {
            Event::Start(Tag::TableHead) => {
                defaults = source[range]
                    .trim()
                    .trim_matches('|')
                    .split('|')
                    .map(str::trim)
                    .take(2)
                    .eq(["Setting", "Default"]);
            }
            Event::Start(Tag::TableRow) if defaults => {
                if let Some(captures) = ROW.captures(&source[range.clone()]) {
                    let pin = captures.get(1).unwrap();
                    if found.is_some() {
                        return vec![];
                    }
                    found = Some(range.start + pin.start()..range.start + pin.end());
                }
            }
            _ => {}
        }
    }
    let Some(range) = found else { return vec![] };
    if &source[range.clone()] == sdk.version.text {
        return vec![];
    }
    vec![Finding {
        code: DEFAULT.code,
        severity: Default::default(),
        primary: Span::new(GUIDE, source, range),
        related: Some(sdk.pin()),
        message: format!(
            "The documented MLIR SDK default differs from CMake's {}",
            sdk.version.text
        ),
        help: "Document the default of MQT_CORE_MLIR_VERSION".into(),
        replacement: Some(sdk.version.text.into()),
    }]
}

const DOCKERFILE: &str = ".devcontainer/Dockerfile";
const ARCHIVE: &str = "https://github.com/munich-quantum-software/setup-mlir/archive/";

pub const CONTAINER: Rule = Rule {
    code: "CORE106",
    name: "devcontainer-mlir-sdk",
    explanation: include_str!("../../../docs/rules/CORE106.md"),
    default: false,
    fix: Fix::Migration,
    check: Check::Sdk {
        target: DOCKERFILE,
        run: container,
    },
};

fn installer(tree: &Tree, source: &str) -> Option<Range<usize>> {
    let mut revision = None;
    for (name, _, list) in commands(tree, source) {
        if !name.eq_ignore_ascii_case("FetchContent_Declare") {
            continue;
        }
        let mut cursor = list.walk();
        let mut args = list
            .named_children(&mut cursor)
            .filter(|n| n.kind() == "argument");
        if !args
            .next()
            .is_some_and(|n| argument(source, n) == "setup_mlir")
        {
            continue;
        }
        if revision.is_some() || argument(source, args.next()?) != "URL" {
            return None;
        }
        let url = args.next()?;
        if args
            .next()
            .is_some_and(|n| argument(source, n) != "URL_HASH")
        {
            return None;
        }
        revision = Some(archive_pin(source, url.byte_range())?);
    }
    revision
}

fn archive_pin(source: &str, range: Range<usize>) -> Option<Range<usize>> {
    let url = &source[range.clone()];
    let sha = url
        .trim_matches('"')
        .strip_prefix(ARCHIVE)?
        .strip_suffix(".tar.gz")?;
    if sha.len() != 40 || !sha.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let start = range.start + url.find(sha)?;
    Some(start..start + sha.len())
}

fn recipe(source: &str) -> Option<(Range<usize>, Range<usize>)> {
    // Migrate only one literal archive extraction followed by its own installer.
    if source.matches("setup-mlir.sh").count() != 1
        || source.matches(ARCHIVE).count() != 1
        || source.contains("<<")
        || source.lines().any(|line| {
            line.trim_start()
                .strip_prefix('#')
                .is_some_and(|s| s.trim_start().to_ascii_lowercase().starts_with("escape"))
        })
    {
        return None;
    }
    static RUN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?m-u)^[ \t]*RUN[ \t]+(?:mkdir -p [\w./-]+ &&[ \t]*(?:\\\r?\n[ \t]*)?)?",
            r"curl[ \t]+(?:-[LsSf]+[ \t]+)*(?<url>https://[\w./-]+)[ \t]*\|[ \t]*",
            r"tar -xz -C (?<dest>[\w./-]+) --strip-components=1[ \t]*\r?\n",
            r"[ \t]*RUN[ \t]+bash (?<dir>[\w./-]+)/installation/setup-mlir\.sh ",
            r"-v (?<sdk>[0-9]+\.[0-9]+\.[0-9]+) -p [\w./-]+",
            r"(?: -a (?:ON|OFF))?(?: && rm -rf [\w./-]+)?[ \t]*\r?$"
        ))
        .unwrap()
    });
    let pins = RUN.captures(source)?;
    let previous = source[..pins.get(0)?.start()]
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'));
    if pins["dest"] != pins["dir"] || previous.is_some_and(|s| s.ends_with('\\')) {
        return None;
    }
    Some((
        archive_pin(source, pins.name("url")?.range())?,
        pins.name("sdk")?.range(),
    ))
}

fn container(sdk: &Sdk, source: &str) -> Vec<Finding> {
    let Some(rev) = &sdk.installer else {
        return vec![];
    };
    let Some((archive, version)) = recipe(source) else {
        return vec![];
    };
    if !sdk.compatible() {
        return vec![];
    }
    [
        ("setup-mlir revision", archive, rev),
        ("MLIR SDK version", version, &sdk.version.range),
    ]
    .into_iter()
    .filter_map(|(name, current, target)| {
        let pin = &sdk.source[target.clone()];
        (source[current.clone()] != *pin).then(|| Finding {
            code: CONTAINER.code,
            severity: Default::default(),
            primary: Span::new(DOCKERFILE, source, current),
            related: Some(Span::new(SETUP, sdk.source, target.clone())),
            message: format!("Dev container {name} differs from CMake"),
            help: "Update the installer and SDK version together".into(),
            replacement: Some(pin.into()),
        })
    })
    .collect()
}
