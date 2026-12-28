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

use annotate_snippets::{AnnotationKind, Level, Renderer, Snippet, renderer::DecorStyle};
use anyhow::{Result, ensure};
use clap::{Parser, Subcommand, ValueEnum};
use mqt_checks::{
    Plan, Sources,
    config::{Config, Settings},
    diagnostic::{Report, Severity},
    edit,
    rules::{Fix, RULES},
};
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(version = env!("MQT_CHECKS_VERSION"), about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    #[arg(long, global = true, default_value = "text")]
    output_format: Format,
    /// Shorthand for --output-format json.
    #[arg(long, global = true)]
    json: bool,
}

#[derive(Clone, Copy, ValueEnum, PartialEq)]
enum Format {
    Text,
    Json,
}

#[derive(Subcommand)]
enum Command {
    /// Check paths relative to the project root.
    Check(Check),
    /// List rules or explain a rule by code.
    Rule {
        /// Filter the index by family (MLIR) or show one explanation (MLIR101).
        selector: Option<String>,
        /// Show every explanation.
        #[arg(long, conflicts_with = "selector")]
        all: bool,
    },
    /// Print a machine-readable JSON Schema.
    Schema { target: Schema },
}

#[derive(Clone, Copy, ValueEnum)]
enum Schema {
    Config,
    Report,
}

#[derive(clap::Args)]
struct Check {
    /// ALL or comma-separated rule codes or families. Replaces configured selection.
    #[arg(long, value_delimiter = ',')]
    select: Vec<String>,
    /// Ignore project configuration.
    #[arg(long)]
    isolated: bool,
    /// Apply eligible edits. Migrations need explicit approval.
    #[arg(long,conflicts_with_all=["diff","show_plan"])]
    fix: bool,
    /// Permit a specific migration during --fix.
    #[arg(long, requires = "fix", value_delimiter = ',')]
    allow_migration: Vec<String>,
    /// Print the proposed patch without writing files.
    #[arg(long, conflicts_with = "show_plan")]
    diff: bool,
    /// Show selected rules and analysis inputs without executing checks.
    #[arg(long)]
    show_plan: bool,
    /// Treat skipped analysis as incomplete execution.
    #[arg(long)]
    strict: bool,
    #[arg(default_value = ".")]
    paths: Vec<PathBuf>,
}

fn render(report: &Report, files: &Sources, previewed: bool) {
    let renderer = Renderer::plain().decor_style(DecorStyle::Unicode);
    for f in &report.diagnostics {
        if previewed && f.replacement.is_some() {
            continue;
        }
        let level = match f.severity {
            Severity::Error => Level::ERROR,
            Severity::Warning => Level::WARNING,
        };
        let mut group = level.primary_title(&f.message).id(f.code).element(
            Snippet::source(files[&f.primary.path].as_str())
                .path(f.primary.path.as_str())
                .annotation(AnnotationKind::Primary.span(f.primary.bytes.clone())),
        );
        if let Some(span) = &f.related {
            group = group.element(
                Snippet::source(files[&span.path].as_str())
                    .path(span.path.as_str())
                    .annotation(
                        AnnotationKind::Context
                            .span(span.bytes.clone())
                            .label("related declaration"),
                    ),
            );
        }
        if f.fix() == Fix::Safe {
            group = group.element(Level::HELP.message("Apply automatically with --fix"));
        } else if let Some(text) = &f.replacement {
            let apply = format!("--fix --allow-migration {}", f.code);
            let hint = if text.is_empty() {
                format!("Remove the highlighted text with {apply}")
            } else if text.len() <= 64 && text.trim() == text && !text.contains(char::is_control) {
                format!("Replace with {text} ({apply})")
            } else {
                format!("Preview with --diff and apply with {apply}")
            };
            group = group.element(Level::HELP.message(hint));
        }
        group = group.element(Level::HELP.message(&f.help));
        eprintln!("{}", renderer.render(&[group]));
    }
    for path in &report.changed {
        eprintln!("Updated {path}")
    }
    for reason in &report.skipped {
        eprintln!("Skipped {reason}")
    }
}

fn check(args: Check, json: bool) -> Result<u8> {
    ensure!(!(json && args.diff), "Choose JSON or a unified diff");
    let config = if args.isolated {
        Config::default()
    } else {
        Config::load()?
    };
    let settings = Settings::resolve(config, args.select)?;
    for code in &args.allow_migration {
        ensure!(
            settings
                .rules
                .iter()
                .any(|r| r.code == code && r.fix == Fix::Migration),
            "Unknown or inactive migration {code}"
        );
    }
    let plan = Plan::new(&settings, &args.paths)?;
    if args.show_plan {
        println!("{}", serde_json::to_string_pretty(&plan.report(&settings))?);
        return Ok(0);
    }
    let (mut report, mut files) = plan.run(&settings)?;
    let incomplete = args.strict && !report.skipped.is_empty();
    if (args.fix || args.diff) && !incomplete {
        let patch = edit::apply(
            &plan,
            &mut report,
            &mut files,
            &settings,
            args.diff,
            &args.allow_migration,
        )?;
        if args.diff {
            print!("{patch}")
        }
    }
    if json {
        println!("{}", serde_json::to_string(&report)?);
    } else {
        render(&report, &files, args.diff && !incomplete);
        if incomplete && (args.diff || args.fix) {
            eprintln!("No edits produced because --strict found skipped inputs");
        }
    }
    if incomplete {
        return Ok(2);
    }
    Ok(u8::from(
        report
            .diagnostics
            .iter()
            .any(|f| f.severity == Severity::Error),
    ))
}

fn run() -> Result<u8> {
    let cli = Cli::parse();
    let json = cli.json || cli.output_format == Format::Json;
    match cli.command {
        Command::Check(args) => return check(args, json),
        Command::Rule { selector, all } => {
            let selected = RULES
                .iter()
                .filter(|r| selector.as_ref().is_none_or(|s| r.matches(s)))
                .collect::<Vec<_>>();
            ensure!(
                !selected.is_empty(),
                "Unknown rule or category. Use 'rule' to list available codes"
            );
            if json {
                println!("{}", serde_json::to_string_pretty(&selected)?);
            } else {
                for r in selected {
                    if all || selector.as_deref() == Some(r.code) {
                        println!("{}", r.explanation);
                    } else {
                        let default = if r.default { " (default)" } else { "" };
                        println!("{:<10} {:<32} {}{default}", r.code, r.name, r.fix);
                    }
                }
            }
        }
        Command::Schema { target } => {
            let schema = match target {
                Schema::Config => schemars::schema_for!(Config),
                Schema::Report => schemars::schema_for!(Report),
            };
            println!("{}", serde_json::to_string_pretty(&schema)?);
        }
    }
    Ok(0)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}
