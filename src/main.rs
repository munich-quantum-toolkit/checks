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

use annotate_snippets::{
    Annotation, AnnotationKind, Level, Renderer, Snippet, renderer::DecorStyle,
};
use anyhow::{Result, ensure};
use clap::{Parser, Subcommand, ValueEnum};
use mqt_checks::{
    Plan, Sources,
    config::{Config, Settings},
    diagnostic::{Report, Severity, Span},
    edit,
    rules::{Fix, RULES},
};
use serde::Serialize;
use std::{
    cmp::Reverse,
    collections::BTreeMap,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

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
    #[arg(long, conflicts_with = "preview")]
    fix: bool,
    /// Permit a specific migration during --fix.
    #[arg(
        long,
        requires = "fix",
        conflicts_with = "preview",
        value_delimiter = ','
    )]
    allow_migration: Vec<String>,
    /// Print the proposed patch without writing files.
    #[arg(long, group = "preview")]
    diff: bool,
    /// Show selected rules and analysis inputs without executing checks.
    #[arg(long, group = "preview")]
    show_plan: bool,
    /// Summarize findings and available edits by rule on stdout.
    #[arg(long, conflicts_with = "preview")]
    statistics: bool,
    /// Treat skipped analysis as incomplete execution.
    #[arg(long)]
    strict: bool,
    #[arg(default_value = ".")]
    paths: Vec<PathBuf>,
}

// A consumer such as head may finish early. Keep the lint status in that case.
fn output(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

fn write_json(value: &impl Serialize, pretty: bool) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    if pretty {
        serde_json::to_writer_pretty(&mut out, value)?;
    } else {
        serde_json::to_writer(&mut out, value)?;
    }
    writeln!(out)?;
    out.flush()
}

fn statistics(report: &Report) -> io::Result<()> {
    #[derive(Default)]
    struct Counts {
        errors: usize,
        warnings: usize,
        edits: usize,
    }
    let mut counts = BTreeMap::<_, Counts>::new();
    for f in &report.diagnostics {
        let c = counts.entry(f.code).or_default();
        match f.severity {
            Severity::Error => c.errors += 1,
            Severity::Warning => c.warnings += 1,
        }
        c.edits += usize::from(f.replacement.is_some());
    }
    let mut rows: Vec<_> = RULES
        .iter()
        .filter_map(|r| counts.remove(r.code).map(|c| (r, c)))
        .collect();
    rows.sort_unstable_by_key(|(r, c)| (Reverse(c.errors + c.warnings), r.code));

    let mut out = io::stdout().lock();
    writeln!(
        out,
        "Rule        Errors  Warnings  Safe fixes  Migrations  Name"
    )?;
    for (r, c) in rows {
        let (safe, migrations) = match r.fix {
            Fix::Migration => (0, c.edits),
            Fix::Safe => (c.edits, 0),
            Fix::None => (0, 0),
        };
        writeln!(
            out,
            "{:<10}  {:>6}  {:>8}  {safe:>10}  {migrations:>10}  {}",
            r.code, c.errors, c.warnings, r.name
        )?;
    }
    Ok(())
}

// Limit the renderer to the annotated lines so it never rescans a whole file per finding.
fn snippet<'a>(
    files: &'a Sources,
    span: &'a Span,
    kind: AnnotationKind,
) -> Snippet<'a, Annotation<'a>> {
    let source = &files[&span.path];
    let start = source[..span.bytes.start].rfind('\n').map_or(0, |i| i + 1);
    // A whole-line edit ends at column one of the next, untouched line.
    let marked = source[span.bytes.clone()].trim_end_matches(['\r', '\n']);
    let stop = span.bytes.start + marked.len();
    let end = source[stop..]
        .find('\n')
        .map_or(source.len(), |i| stop + i + 1);
    let mark = kind.span(span.bytes.start - start..stop - start);
    Snippet::source(&source[start..end])
        .line_start(span.line)
        .path(span.path.as_str())
        .annotation(match kind {
            AnnotationKind::Context => mark.label("related declaration"),
            _ => mark,
        })
}

fn render(report: &Report, files: &Sources, previewed: bool) -> io::Result<()> {
    let mut err = io::stderr().lock();
    let renderer = Renderer::plain().decor_style(DecorStyle::Unicode);
    for f in &report.diagnostics {
        if previewed && f.replacement.is_some() {
            continue;
        }
        let level = match f.severity {
            Severity::Error => Level::ERROR,
            Severity::Warning => Level::WARNING,
        };
        let mut group = level.primary_title(&f.message).id(f.code).element(snippet(
            files,
            &f.primary,
            AnnotationKind::Primary,
        ));
        if let Some(span) = &f.related {
            group = group.element(snippet(files, span, AnnotationKind::Context));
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
        writeln!(err, "{}", renderer.render(&[group]))?;
    }
    Ok(())
}

fn notices(report: &Report) -> io::Result<()> {
    let mut err = io::stderr().lock();
    for path in &report.changed {
        writeln!(err, "Updated {path}")?;
    }
    for reason in &report.skipped {
        writeln!(err, "Skipped {reason}")?;
    }
    Ok(())
}

fn check(args: Check, json: bool) -> Result<u8> {
    ensure!(!(json && args.diff), "Choose JSON or a unified diff");
    ensure!(!(json && args.statistics), "Choose JSON or statistics");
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
    let plan = Plan::new(settings, &args.paths)?;
    if args.show_plan {
        output(write_json(&plan.report(), true))?;
        return Ok(0);
    }
    let (mut report, mut files) = plan.run()?;
    let incomplete = args.strict && !report.skipped.is_empty();
    if (args.fix || args.diff) && !incomplete {
        let patch = edit::apply(
            &plan,
            &mut report,
            &mut files,
            args.diff,
            &args.allow_migration,
        )?;
        if args.diff {
            output(io::stdout().write_all(patch.as_bytes()))?;
        }
    }
    if json {
        output(write_json(&report, false))?;
    } else {
        if args.statistics {
            output(statistics(&report))?;
        } else {
            output(render(&report, &files, args.diff && !incomplete))?;
        }
        output(notices(&report))?;
        if incomplete && (args.diff || args.fix) {
            output(writeln!(
                io::stderr(),
                "No edits produced because --strict found skipped inputs"
            ))?;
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
                output(write_json(&selected, true))?;
            } else {
                let mut out = io::stdout().lock();
                output(selected.into_iter().try_for_each(|r| {
                    if all || selector.as_deref() == Some(r.code) {
                        writeln!(out, "{}", r.explanation)
                    } else {
                        let default = if r.default { " (default)" } else { "" };
                        writeln!(out, "{:<10} {:<32} {}{default}", r.code, r.name, r.fix)
                    }
                }))?;
            }
        }
        Command::Schema { target } => {
            let schema = match target {
                Schema::Config => schemars::schema_for!(Config),
                Schema::Report => schemars::schema_for!(Report),
            };
            output(write_json(&schema, true))?;
        }
    }
    Ok(0)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            let _ = writeln!(io::stderr(), "error: {e:#}");
            ExitCode::from(2)
        }
    }
}
