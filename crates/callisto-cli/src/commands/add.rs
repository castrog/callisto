use std::fs;
use std::process::ExitCode;

use callisto_graph::DependencyResolver;
use callisto_model::format::{Changeset, Entry};
use callisto_model::{AddReport, ApplyPermit, Severity, SCHEMA_VERSION};
use inquire::validator::Validation;
use inquire::{Confirm, Text};

use crate::cli::{AddArgs, GlobalArgs, OutputFormat};
use crate::error::CliError;
use crate::output::{advise, emit_line, emit_report, log_line, prompt_line};
use crate::runner::CliCommandRunner;
use crate::tty::{self, Listed};
use crate::workspace::load_workspace;

pub fn handle(args: AddArgs, global: &GlobalArgs) -> Result<ExitCode, CliError> {
    let runner = CliCommandRunner;
    let ws = load_workspace(global, &runner)?;

    let mut entries = Vec::new();
    // A run that cannot prompt says so before any flag is checked.
    let prompts = args
        .packages
        .is_empty()
        .then(|| {
            tty::Prompts::detect(global.format).ok_or_else(|| {
                let mut missing = vec!["--package"];
                missing.extend(args.summary.is_none().then_some("--summary"));
                CliError::NotATty { missing }
            })
        })
        .transpose()?;
    // Built before any prompt, so a blank flag fails before the review.
    let mut summary = args.summary.as_deref().map(Summary::new).transpose()?;
    let mut wizard = false;

    if let Some(prompts) = prompts {
        // The same derivation `status` reports as `changed_since_last_tag`.
        let packages: Vec<&callisto_model::Package> = ws.graph.packages().collect();
        let changed = ws
            .tags()
            .and_then(|tags| callisto_graph::changed::changed_since_last_tag(&packages, tags, ws.git_access()));
        let choices = wizard_choices(packages.iter().copied(), changed);
        let mut prompter = TerminalAddPrompter { _allowed: prompts };
        let Some((chosen, written)) = run_wizard(&choices, summary.clone(), global.dry_run, &mut prompter)? else {
            return Ok(ExitCode::SUCCESS);
        };
        entries = chosen;
        summary = Some(written);
        wizard = true;
    } else {
        // Non-interactive mode (flags supplied via CLI or agent)
        let mut given = std::collections::HashSet::with_capacity(args.packages.len());
        for pkg_str in args.packages {
            let (name, sev_str) = pkg_str
                .rsplit_once(':')
                .ok_or_else(|| CliError::AddInvalidPackageSpec { spec: pkg_str.clone() })?;

            let severity = parse_severity(sev_str)?;

            // Resolves by any registered native name (not just a package's
            // primary/display name), reporting E102/E103 on a miss or
            // ecosystem-ambiguous bare name.
            callisto_graph::ConfigError::require_qualified(name, "--package")
                .map_err(callisto_graph::GraphError::Config)?;
            let resolved = ws.identity.resolve(name)?;

            // Keyed by the package each selector resolves to, so two ids of one package are one package twice.
            let package = resolved.display_name();
            if !given.insert(resolved) {
                return Err(CliError::AddDuplicatePackage {
                    package: name.to_owned(),
                });
            }

            entries.push(Entry {
                // Use display_name() so "cargo/foo" is preserved, not just "foo".
                // In a polyglot workspace, the bare name is ambiguous across ecosystems.
                name: package,
                severity,
            });
        }
    }

    let summary = summary.ok_or(CliError::AddSummaryRequired)?;
    let changeset = Changeset {
        entries,
        summary: summary.0,
    };
    let text = callisto_model::format::write_changeset(&changeset)?;

    let changeset_dir = ws.root.join(&ws.config.changesets_dir);
    let archive_dir = ws.root.join(ws.config.pre_archive_dir());

    let Some(permit) = ApplyPermit::granted_unless_dry_run(global.dry_run) else {
        // Compute what WOULD be written, but never touch disk.
        let filename = unused_changeset_filename(&changeset_dir, &archive_dir)?;
        let rel_path = ws.config.changesets_dir.join(&filename).to_string_lossy().into_owned();
        match global.format {
            OutputFormat::Json => {
                let report = AddReport {
                    schema_version: SCHEMA_VERSION,
                    path: rel_path,
                    content: Some(text),
                    diagnostics: vec![],
                };
                emit_report(&mut crate::output::stdout(), &report, true)?;
            }
            OutputFormat::Text => {
                emit_line(&format!(
                    "[DRY-RUN] Would add changeset: {rel_path} (no files written)\n\n{text}"
                ))?;
            }
        }
        return Ok(ExitCode::SUCCESS);
    };

    fs::create_dir_all(&changeset_dir)?;
    let filename = create_changeset(&changeset_dir, &archive_dir, &text, &permit, generate_human_slug)?;
    let rel_path = ws.config.changesets_dir.join(&filename).to_string_lossy().into_owned();

    match global.format {
        OutputFormat::Json => {
            let report = AddReport {
                schema_version: SCHEMA_VERSION,
                path: rel_path,
                content: None,
                diagnostics: vec![],
            };
            emit_report(&mut crate::output::stdout(), &report, false)?;
        }
        OutputFormat::Text => {
            log_line(global.format, &format!("Added changeset: {rel_path}"))?;
        }
    }
    if wizard {
        advise(
            &mut std::io::stderr(),
            "Next: commit it with your change; `callisto release --dry-run` previews the release.\n",
        );
    }

    Ok(ExitCode::SUCCESS)
}

/// A changeset summary: trimmed, with LF line ends, and never blank, whichever way it was supplied.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Summary(String);

impl Summary {
    /// A leading byte-order mark (some editors save one) is dropped and CRLF line ends become LF.
    fn new(text: &str) -> Result<Self, CliError> {
        let trimmed = text.trim_start_matches('\u{feff}').trim();
        if trimmed.is_empty() {
            return Err(CliError::AddSummaryEmpty);
        }
        Ok(Self(trimmed.replace("\r\n", "\n").replace('\r', "\n")))
    }
}

/// The wizard's questions; a scripted implementation drives tests. Esc or Ctrl-C at any of them is
/// [`CliError::Cancelled`].
trait AddPrompter {
    /// The indices of the packages the contributor picked; `marked` ones are picked when they just press Enter.
    fn pick(
        &mut self,
        heading: &str,
        items: &[Listed],
        marked: &[bool],
        empty_ok: bool,
    ) -> Result<Vec<usize>, CliError>;
    /// The summary; an empty answer opens `$EDITOR` for a longer one. `None` when the editor saves nothing.
    fn summary(&mut self, prompt: &str) -> Result<Option<Summary>, CliError>;
    fn confirm(&mut self, prompt: &str, default: bool) -> Result<bool, CliError>;
}

struct TerminalAddPrompter {
    _allowed: tty::Prompts,
}

impl AddPrompter for TerminalAddPrompter {
    fn pick(
        &mut self,
        heading: &str,
        items: &[Listed],
        marked: &[bool],
        empty_ok: bool,
    ) -> Result<Vec<usize>, CliError> {
        tty::pick_many(heading, items, marked, empty_ok)
    }

    fn summary(&mut self, prompt: &str) -> Result<Option<Summary>, CliError> {
        let mut editor = tty::Editor::from_env();
        loop {
            let hint = match &editor {
                Some(editor) => format!("{prompt} (leave empty to open ${}; Esc cancels)", editor.variable()),
                None => format!("{prompt} (Esc cancels)"),
            };
            let opens_editor = editor.is_some();
            let line = Text::new(&hint)
                .with_validator(move |line: &str| {
                    Ok(match Summary::new(line) {
                        Err(_) if !(opens_editor && line.is_empty()) => {
                            Validation::Invalid("the summary cannot be blank".into())
                        }
                        _ => Validation::Valid,
                    })
                })
                .prompt()?;
            if let Ok(summary) = Summary::new(&line) {
                return Ok(Some(summary));
            }
            // The validator lets an empty line through only when there is an editor to open.
            let Some(chosen) = editor.take() else { continue };
            match chosen.edit() {
                Ok(saved) => return Ok(saved.and_then(|text| Summary::new(&text).ok())),
                // The answers so far are kept: the summary is asked for inline instead.
                Err(unusable) => advise(&mut std::io::stderr(), format_args!("warning: {unusable}\n")),
            }
        }
    }

    fn confirm(&mut self, prompt: &str, default: bool) -> Result<bool, CliError> {
        Ok(Confirm::new(prompt).with_default(default).prompt()?)
    }
}

/// A package the wizard offers, and whether it changed since its last tag.
struct Choice {
    item: Listed,
    changed: bool,
}

/// The interactive wizard (as in `@changesets/cli`): packages, which are major, which of the rest are minor (the
/// remainder default to patch), a summary unless one was given, then a review to confirm (a dry run writes nothing, so
/// it does not ask). Changed packages are listed
/// first and marked, so Enter picks them. `None` when the contributor declines the review or the editor saves nothing, having been
/// told nothing was written.
fn run_wizard(
    choices: &[Choice],
    summary: Option<Summary>,
    dry_run: bool,
    prompter: &mut impl AddPrompter,
) -> Result<Option<(Vec<Entry>, Summary)>, CliError> {
    let answers = ask(choices, summary, dry_run, prompter)?;
    if answers.is_none() {
        prompt_line(tty::CANCELLED)?;
    }
    Ok(answers)
}

fn ask(
    choices: &[Choice],
    summary: Option<Summary>,
    dry_run: bool,
    prompter: &mut impl AddPrompter,
) -> Result<Option<(Vec<Entry>, Summary)>, CliError> {
    if choices.is_empty() {
        return Err(CliError::AddNoPackagesInWorkspace);
    }

    let mut ordered: Vec<&Choice> = choices.iter().collect();
    ordered.sort_by_key(|choice| !choice.changed);
    let items: Vec<Listed> = ordered.iter().map(|choice| choice.item.clone()).collect();
    let changed: Vec<bool> = ordered.iter().map(|choice| choice.changed).collect();
    let selected_indices = prompter.pick(
        "Packages in this change (* changed since its last release):",
        &items,
        &changed,
        false,
    )?;
    if selected_indices.is_empty() {
        return Err(CliError::AddNoPackagesSelected);
    }
    let selected_packages: Vec<Listed> = selected_indices.into_iter().map(|i| items[i].clone()).collect();
    let unmarked = vec![false; selected_packages.len()];

    let majors = prompter.pick(
        "Which are a MAJOR bump? (breaking changes only)",
        &selected_packages,
        &unmarked,
        true,
    )?;
    let major_set: std::collections::HashSet<usize> = majors.into_iter().collect();

    let minor_candidates: Vec<Listed> = selected_packages
        .iter()
        .enumerate()
        .filter(|(idx, _)| !major_set.contains(idx))
        .map(|(_, item)| item.clone())
        .collect();
    let minor_set: std::collections::HashSet<String> = if minor_candidates.is_empty() {
        std::collections::HashSet::new()
    } else {
        let minors = prompter.pick(
            "Which are a MINOR bump? (the rest get PATCH)",
            &minor_candidates,
            &unmarked[..minor_candidates.len()],
            true,
        )?;
        minors
            .into_iter()
            .map(|idx| minor_candidates[idx].name.clone())
            .collect()
    };

    let entries: Vec<Entry> = selected_packages
        .iter()
        .enumerate()
        .map(|(idx, item)| Entry {
            name: item.name.clone(),
            severity: if major_set.contains(&idx) {
                Severity::Major
            } else if minor_set.contains(&item.name) {
                Severity::Minor
            } else {
                Severity::Patch
            },
        })
        .collect();

    let summary = match summary {
        Some(summary) => summary,
        None => match prompter.summary("Changelog summary")? {
            Some(summary) => summary,
            None => return Ok(None),
        },
    };

    // A changeset that cannot be written is refused before the question, not after the user confirms it.
    callisto_model::format::write_changeset(&Changeset {
        entries: entries.clone(),
        summary: summary.0.clone(),
    })?;
    prompt_line(&review(&entries, &summary.0))?;
    if dry_run || prompter.confirm("Write this changeset?", true)? {
        Ok(Some((entries, summary)))
    } else {
        Ok(None)
    }
}

/// What the changeset will record: each package's bump, then the summary as it reaches the changelog.
fn review(entries: &[Entry], summary: &str) -> String {
    let mut text = String::from("\nThis changeset records:\n");
    for entry in entries {
        // A control character in a manifest's name must not drive the terminal.
        text.push_str(&format!(
            "  {:<5}  {}\n",
            entry.severity.to_string(),
            entry.name.escape_debug()
        ));
    }
    text.push('\n');
    for line in summary.trim().lines() {
        text.push_str(&format!("  {line}\n"));
    }
    text
}

/// Parses a CLI-supplied severity string, reporting every value `Severity`
/// actually accepts (`none`, `patch`, `minor`, `major`) on failure -- not a
/// stale subset that omits `none`.
fn parse_severity(sev_str: &str) -> Result<Severity, CliError> {
    sev_str.parse().map_err(|_err| CliError::InvalidSeverity {
        value: sev_str.to_string(),
    })
}

/// The wizard's packages, named by `.display_name()` so `cargo/foo` and `npm/foo` stay distinct in a polyglot workspace.
/// When the changed packages cannot be worked out, says so once and offers every package unpicked.
fn wizard_choices<'a>(
    packages: impl Iterator<Item = &'a callisto_model::Package>,
    changed: Result<std::collections::BTreeMap<callisto_model::PackageId, bool>, callisto_graph::GraphError>,
) -> Vec<Choice> {
    let changed = changed.unwrap_or_else(|error| {
        advise(
            &mut std::io::stderr(),
            format_args!(
                "warning: could not tell which packages changed since their last release, so none is picked: {error}\n"
            ),
        );
        std::collections::BTreeMap::new()
    });
    packages
        .map(|pkg| Choice {
            item: Listed {
                name: pkg.id.display_name(),
                id: pkg.canonical_id().display_name(),
            },
            changed: changed.get(&pkg.id).copied().unwrap_or(false),
        })
        .collect()
}

/// Writes `text` to a new file in `dir` named by `next_slug`, trying another slug whenever the name is taken, including
/// by a changeset another process created after this one looked. Nothing already in `dir` is ever replaced.
fn create_changeset(
    dir: &std::path::Path,
    archive: &std::path::Path,
    text: &str,
    permit: &ApplyPermit,
    mut next_slug: impl FnMut() -> String,
) -> Result<String, CliError> {
    // 8,000 possible slugs: more than a few attempts only happens when nearly all of them are taken.
    for _ in 0..64 {
        let filename = format!("{}.md", next_slug());
        if archived(archive, &filename)? {
            continue;
        }
        let path = dir.join(&filename);
        match callisto_model::atomic::atomic_write_new(&path, text, permit) {
            Ok(()) => return Ok(filename),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(source) => {
                return Err(CliError::Io {
                    source,
                    path: Some(path),
                })
            }
        }
    }
    Err(CliError::Io {
        source: std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "no unused changeset filename found after 64 attempts",
        ),
        path: Some(dir.to_path_buf()),
    })
}

/// Whether a Changesets v3 pre cycle archived a note under `filename`; a new note there would read as its duplicate.
fn archived(archive: &std::path::Path, filename: &str) -> Result<bool, CliError> {
    let path = archive.join(filename);
    callisto_model::strict_fs::exists(&path).map_err(|source| CliError::Io {
        source,
        path: Some(path),
    })
}

/// Picks a changeset filename that does not exist yet, so a slug collision never overwrites a pending changeset.
fn unused_changeset_filename(dir: &std::path::Path, archive: &std::path::Path) -> Result<String, CliError> {
    // 8,000 possible slugs: more than a few attempts only happens when nearly all of them are taken.
    for _ in 0..64 {
        let filename = format!("{}.md", generate_human_slug());
        let path = dir.join(&filename);
        let taken = callisto_model::strict_fs::exists(&path).map_err(|source| CliError::Io {
            source,
            path: Some(path.clone()),
        })?;
        if !taken && !archived(archive, &filename)? {
            return Ok(filename);
        }
    }
    Err(CliError::Io {
        source: std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "no unused changeset filename found after 64 attempts",
        ),
        path: Some(dir.to_path_buf()),
    })
}

fn generate_human_slug() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let adjectives = [
        "swift", "clever", "bright", "silent", "brave", "calm", "eager", "gentle", "happy", "jolly", "keen", "lively",
        "mighty", "noble", "proud", "quick", "radiant", "sharp", "tough", "vivid",
    ];
    let nouns = [
        "foxes", "hawks", "wolves", "eagles", "bears", "lions", "otters", "pandas", "falcons", "tigers", "dolphins",
        "panthers", "cheetahs", "leopards", "ravens", "badgers", "lynxes", "cobras", "owls", "stags",
    ];
    let verbs = [
        "run", "fly", "leap", "soar", "dash", "hunt", "glide", "climb", "swim", "roar", "pounce", "sprint", "chase",
        "race", "bound", "drift", "jump", "strut", "spin", "surge",
    ];

    // Each word list has 20 entries; consecutive counter values map to unique triples (a = idx % 20, n = (idx / 20) % 20,
    // v = (idx / 400) % 20), a bijection on 0..7999. A timestamp-derived offset varies the start across process restarts.
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);

    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    // Shift ts right to get a slowly-varying cross-run offset (changes every ~1 µs).
    let offset = (ts >> 10) % 8000;
    let idx = (count + offset) % 8000;

    let a = adjectives[(idx % 20) as usize];
    let n = nouns[((idx / 20) % 20) as usize];
    let v = verbs[((idx / 400) % 20) as usize];

    format!("{a}-{n}-{v}")
}

#[cfg(test)]
mod tests;
