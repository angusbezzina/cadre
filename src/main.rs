mod agent;
mod bundle;
mod collab;
mod config;
mod critique;
mod debate;
mod discover;
mod edits;
mod engine;
mod exit;
mod icons;
mod limits;
mod md;
mod prime;
mod recipes;
mod report;
mod schema;
mod share;
mod skill;
mod store;
mod structured;
mod usage;
mod util;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use config::{set_top_level, toml_list, Config, Format};
use exit::{exit, NO_AGENTS, USAGE};
use limits::Length;
use serde_json::{json, Value};
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use store::{CollabInputs, ContextDoc, DebateInputs, RunInputs, Store};

#[derive(Parser)]
#[command(
    name = "cadre",
    version,
    about = "Convene the AI agents on your machine to debate a question, collaborate on an artifact or critique existing work.",
    after_help = "Start here: `cadre agents`, then `cadre debate \"<question>\"`. For agents: `cadre prime`."
)]
struct Cli {
    /// One JSON object on stdout, NDJSON progress events on stderr
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List agents, set the roster or judge, or test one agent
    #[command(
        after_help = "Examples:\n  cadre agents\n  cadre agents use claude codex ollama:glm-4.7-flash\n  cadre agents judge panel\n  cadre agents test codex\n  cadre agents rank"
    )]
    Agents {
        /// List every built-in preset, not only the ones usable or configured here
        #[arg(long)]
        all: bool,
        #[command(subcommand)]
        sub: Option<AgentsCmd>,
    },
    /// Debate a question; returns the winner, its model, the rationale and the logic
    #[command(
        after_help = "Examples:\n  cadre debate \"Monorepo or polyrepo for three services?\"\n  cadre debate - --agents claude,codex --rounds 2 --json < question.md"
    )]
    Debate(DebateArgs),
    /// Review existing work and return one prioritised set of changes with evidence
    #[command(
        after_help = "Examples:\n  cadre critique \"Can we ship this?\" --from plan.md\n  git diff main | cadre critique --type code --from -\n  cadre critique --run last\n\nEvery reviewer receives the supplied material. Use --grounded only to allow access to the current folder."
    )]
    Critique(critique::Args),
    /// Collaborate on any artifact: a document (the default), onepager, mock, epic, files or one of your recipes
    #[command(
        after_help = "Recipes: doc (the default when none is named), onepager, mock, epic, files, and any folder in ~/.config/cadre/recipes or ./.cadre/recipes (`cadre recipes`).\n\nExamples:\n  cadre collab \"Write release notes for v2 from the changelog\" --context CHANGELOG.md\n  cadre collab doc \"Tighten this README for new users\" --from README.md --out out\n  cadre collab onepager \"Should we move sign-in to passkeys?\" --out .\n  cadre collab mock \"Billing settings with a danger zone\" --shell web --out .\n  cadre collab files \"A Makefile and CI workflow for this crate\" --out ci\n  cadre collab epic \"Offline mode\" && cadre apply last --yes\n  cadre collab revise last \"Shorter, and lead with the install step\"\n  cadre collab onepager \"...\" --rounds 3 --format md"
    )]
    Collab(CollabArgs),
    /// Create a collab epic's issues with bd (prints the plan unless --yes)
    Apply {
        /// Run id, a prefix of one, or `last`
        run: String,
        #[arg(long)]
        yes: bool,
    },
    /// Show a finished run's result; re-render its page with --length, --format (md or html) or --template
    Show {
        run: String,
        /// Re-render a debate or critique at this length
        #[arg(long)]
        length: Option<Length>,
        #[arg(long)]
        format: Option<Format>,
        #[arg(long)]
        template: Option<PathBuf>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Print the skill that teaches an agent to use cadre; `install` writes it for the agents here
    #[command(
        after_help = "Examples:\n  cadre skill                  print SKILL.md\n  cadre skill install          write it for every agent installed here\n  cadre skill install --agents claude --dry-run"
    )]
    Skill {
        #[command(subcommand)]
        sub: Option<SkillCmd>,
    },
    /// Write the built-in HTML templates to a folder so you can restyle them
    #[command(
        after_help = "Examples:\n  cadre templates export ~/cadre-templates\n  then set templates_dir = \"~/cadre-templates\" in your config"
    )]
    Templates {
        #[command(subcommand)]
        sub: TemplatesCmd,
    },
    /// Finish an interrupted run without repeating finished turns
    Resume { run: String },
    /// Run a finished run again, with its settings unless you change them
    #[command(
        after_help = "Examples:\n  cadre rerun last\n  cadre rerun 20261127-181608-3a1d --agents claude,codex --rounds 1 --judge panel\n  cadre rerun 20261129-200000-3f2a --agents claude,codex,agy --lead codex"
    )]
    Rerun(RerunArgs),
    /// Upload a run's page and print a link to it: a secret GitHub gist, or your `[share] command`
    #[command(
        after_help = "Uploads immediately; use --dry-run to write the files and inspect warnings without uploading.\n\nExamples:\n  cadre share                upload the latest run\n  cadre share --dry-run      write the files and show what would be sent\n  cadre share --remove       take the latest run's link down\n  cadre share <run>          upload a specific run"
    )]
    Share {
        /// Run id or `last` (defaults to the latest run)
        #[arg(default_value = "last")]
        run: String,
        /// Deprecated no-op (cadre share now uploads directly; use --dry-run to preview)
        #[arg(long, hide = true)]
        yes: bool,
        /// Write the files and show what would be uploaded; upload nothing
        #[arg(long, conflicts_with = "remove")]
        dry_run: bool,
        /// Take the run's newest link down
        #[arg(long)]
        remove: bool,
    },
    /// List recent runs
    Runs {
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// List the recipes collab can make, or export one as a folder to start your own
    #[command(
        after_help = "A recipe folder holds recipe.toml (describe, guidance, checks, sections, word limits) and an optional template.html. See docs/recipes.md.\n\nExamples:\n  cadre recipes\n  cadre recipes export release-notes        writes ./.cadre/recipes/release-notes\n  cadre collab release-notes \"Notes for v2.1\" --context CHANGELOG.md"
    )]
    Recipes {
        #[command(subcommand)]
        sub: Option<RecipesCmd>,
    },
    /// Print a JSON Schema for cadre's output
    Schema { name: SchemaName },
    /// A short usage guide for agents (hooks, skills, system prompts)
    Prime,
    /// Write a starting config with the detected roster and judge
    Init {
        #[arg(long)]
        force: bool,
    },
    /// Explain every agent that is not usable, and the fix
    Doctor {
        /// Give the fix for every built-in preset, not only those configured or installed
        #[arg(long)]
        all: bool,
    },
}

#[derive(Subcommand)]
enum TemplatesCmd {
    /// Write onepager.html and mock.html into DIR (default ./cadre-templates)
    Export {
        dir: Option<PathBuf>,
        /// Overwrite files that already exist
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
enum RecipesCmd {
    /// Write a recipe folder NAME, starting from the built-in doc recipe
    Export {
        name: String,
        /// The folder to write it in (default ./.cadre/recipes)
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Overwrite files that already exist
        #[arg(long)]
        force: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum ShellArg {
    Web,
    Desktop,
    Mobile,
}

#[derive(Subcommand)]
enum AgentsCmd {
    /// Set the roster used when --agents is not given
    Use { agents: Vec<String> },
    /// Set the default judge: an agent, or `panel` (every participant judges, none scores itself)
    Judge { judge: String },
    /// Run the conformance checks against one agent (makes three small calls)
    Test { agent: String },
    /// Rank installed agents by sessions in the last 30 days
    Rank,
}

#[derive(Subcommand)]
enum SkillCmd {
    /// Write SKILL.md where each agent looks for skills (rewrites only what changed)
    Install {
        /// Only these: shared (Codex and others reading ~/.agents/skills), claude, agy
        #[arg(long, value_delimiter = ',')]
        agents: Vec<String>,
        /// Say what would be written, and write nothing
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum SchemaName {
    Verdict,
    Critique,
    Collab,
    Event,
    Share,
    Bundle,
}

#[derive(Args)]
struct Common {
    /// Agents to convene, comma-separated (agent or agent:model)
    #[arg(long, value_delimiter = ',')]
    agents: Vec<String>,
    /// Let agents read the current directory (read-only)
    #[arg(long)]
    grounded: bool,
    /// A file to give every agent as material (repeatable)
    #[arg(long = "context")]
    context: Vec<PathBuf>,
    /// Seconds each turn may take
    #[arg(long)]
    timeout: Option<u64>,
}

#[derive(Args)]
struct DebateArgs {
    /// The question; `-` or nothing reads it from stdin
    question: Option<String>,
    #[command(flatten)]
    common: Common,
    /// Rebuttal rounds after the openings
    #[arg(long)]
    rounds: Option<u32>,
    /// Judge: an agent, or `panel`. Default: your configured judge, else your most-used agent
    #[arg(long)]
    judge: Option<String>,
    /// Also copy the HTML report (debate.html) here
    #[arg(long)]
    out: Option<PathBuf>,
    /// How much of the result to show: short, page or full (default: your configured length, else page)
    #[arg(long)]
    length: Option<Length>,
    /// Override a length limit for this run, e.g. decision=60 or claims=3 (0 turns one off; repeatable or comma-separated)
    #[arg(long = "limit", value_delimiter = ',', value_name = "KEY=WORDS")]
    limits: Vec<String>,
}

/// What `cadre rerun` may change; everything else comes from the run.
#[derive(Args)]
struct RerunArgs {
    /// Run id, a prefix of one, or `last`
    run: String,
    /// Agents to convene instead, comma-separated (agent or agent:model)
    #[arg(long, value_delimiter = ',')]
    agents: Vec<String>,
    /// Collab or critique lead (one of the agents)
    #[arg(long)]
    lead: Option<String>,
    /// Collab onepager only: auto (default), decision (memo) or artifact (finished copy)
    #[arg(long)]
    mode: Option<recipes::onepager::OnePagerMode>,
    /// Collab only: allow substituting another usable agent outside the roster when a draft fails
    #[arg(long)]
    substitute: bool,
    /// Debate rebuttal rounds or critique challenge rounds (0 to 3 for critique)
    #[arg(long)]
    rounds: Option<u32>,
    /// Debate only: an agent, or `panel`
    #[arg(long)]
    judge: Option<String>,
    /// Debate or critique: how much of the result to show: short, page or full
    #[arg(long)]
    length: Option<Length>,
    /// Debate only: override a length limit, e.g. detail=100 (repeatable or comma-separated)
    #[arg(long = "limit", value_delimiter = ',', value_name = "KEY=WORDS")]
    limits: Vec<String>,
    /// Let the agents read the folder the run worked in (read-only)
    #[arg(long, conflicts_with = "ungrounded")]
    grounded: bool,
    /// Keep the agents out of that folder
    #[arg(long)]
    ungrounded: bool,
    /// Seconds each turn may take
    #[arg(long)]
    timeout: Option<u64>,
}

#[derive(Args)]
struct CollabArgs {
    /// [RECIPE] BRIEF: a recipe (default doc) and the brief (`-` or nothing reads stdin); or `revise RUN FEEDBACK`
    #[arg(num_args = 0..=3, value_name = "ARGS")]
    args: Vec<String>,
    #[command(flatten)]
    common: Common,
    /// Start from an existing file instead of a blank page (`-` reads stdin); agents propose edits to it (doc, user recipes; repeatable for files)
    #[arg(long)]
    from: Vec<PathBuf>,
    /// The most fix rounds after the checks (0 to 3; default 1, or collab_rounds in config). Stops early when the checks pass
    #[arg(long)]
    rounds: Option<u32>,
    /// The agent that merges the drafts (default: first in the roster)
    #[arg(long)]
    lead: Option<String>,
    /// The page's format: html (default) or md
    #[arg(long)]
    format: Option<Format>,
    /// One-pager mode: auto (default), decision (decision memo) or artifact (finished copy)
    #[arg(long)]
    mode: Option<recipes::onepager::OnePagerMode>,
    /// Allow substituting another usable agent outside the roster when a draft fails
    #[arg(long)]
    substitute: bool,
    /// Render into your own HTML template (doc, onepager, mock or a user recipe)
    #[arg(long)]
    template: Option<PathBuf>,
    /// The mock's frame: a web app, a desktop app or a mobile app
    #[arg(long)]
    shell: Option<ShellArg>,
    /// Also copy the files here
    #[arg(long)]
    out: Option<PathBuf>,
}

fn main() {
    let cli = Cli::parse();
    agent::install_signal_handlers();
    let json = cli.json || std::env::var("CADRE_JSON").as_deref() == Ok("1");
    let code = match run(cli.cmd, json) {
        Ok(c) => c,
        Err(e) => {
            let (code, msg) = exit::classify(&e);
            if json {
                println!(
                    "{}",
                    json!({"schemaVersion": store::SCHEMA_VERSION, "error": {"code": code, "message": msg}})
                );
            } else {
                eprintln!("cadre: {msg}");
            }
            code
        }
    };
    std::process::exit(code);
}

fn print(v: &Value, json: bool, human: impl FnOnce()) {
    if json {
        println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
    } else {
        human();
    }
}

fn run(cmd: Cmd, json: bool) -> Result<i32> {
    match cmd {
        Cmd::Agents { all, sub } => cmd_agents(sub, all, json),
        Cmd::Doctor { all } => cmd_doctor(all, json),
        Cmd::Debate(a) => cmd_debate(a, json),
        Cmd::Critique(a) => critique::start(a, json),
        Cmd::Collab(a) => cmd_collab(a, json),
        Cmd::Apply { run, yes } => {
            let dir = store::resolve(&run)?;
            let cwd = std::env::current_dir()?;
            let v = recipes::epic::apply(&dir, yes, &cwd)?;
            print(&v, json, || {
                if yes {
                    println!(
                        "Created epic {} with {} features and {} tasks in {}",
                        v["epic_id"].as_str().unwrap_or(""),
                        v["features"],
                        v["tasks"],
                        cwd.display()
                    );
                } else {
                    println!(
                        "Would create epic \"{}\" with {} features, {} tasks and {} dependencies in {}.\nRun again with --yes to create it.",
                        v["epic"].as_str().unwrap_or(""),
                        v["features"],
                        v["tasks"],
                        v["dependencies"],
                        cwd.display()
                    );
                }
            });
            Ok(0)
        }
        Cmd::Show {
            run,
            length,
            format,
            template,
            out,
        } => cmd_show(&run, length, format, template, out, json),
        Cmd::Skill { sub: None } => {
            print!("{}", skill::SKILL);
            Ok(0)
        }
        Cmd::Skill {
            sub: Some(SkillCmd::Install { agents, dry_run }),
        } => {
            let done = skill::install(&agents, dry_run).map_err(|e| exit(USAGE, e))?;
            let v = json!({"schemaVersion": store::SCHEMA_VERSION, "skill": "cadre", "installed": done});
            print(&v, json, || {
                for i in &done {
                    println!("{:<13} {:<7} {}", i.status, i.agent, i.path.display());
                }
                if !dry_run && done.iter().any(|i| i.status != "unchanged") {
                    println!("Restart a running agent to load the skill.");
                }
            });
            Ok(0)
        }
        Cmd::Templates {
            sub: TemplatesCmd::Export { dir, force },
        } => cmd_templates_export(dir, force, json),
        Cmd::Resume { run } => cmd_resume(&run, json),
        Cmd::Rerun(a) => cmd_rerun(a, json),
        Cmd::Share {
            run,
            yes: _,
            dry_run,
            remove,
        } => share::cmd(
            share::Args {
                run,
                dry_run,
                remove,
                json,
            },
            &Config::load()?,
        ),
        Cmd::Runs { limit } => cmd_runs(limit, json),
        Cmd::Recipes { sub } => cmd_recipes(sub, json),
        Cmd::Schema { name } => {
            println!("{}", serde_json::to_string_pretty(&output_schema(name))?);
            Ok(0)
        }
        Cmd::Prime => {
            print!("{}", prime::PRIME);
            Ok(0)
        }
        Cmd::Init { force } => cmd_init(force, json),
    }
}

fn guard_depth() -> Result<()> {
    if std::env::var("CADRE_DEPTH")
        .map(|d| d != "0" && !d.is_empty())
        .unwrap_or(false)
    {
        return Err(exit(USAGE, "cadre is already running above this process (CADRE_DEPTH is set); a nested run is refused"));
    }
    Ok(())
}

fn read_input(arg: Option<String>, what: &str) -> Result<String> {
    Ok(read_verbatim(arg, what)?.trim().to_owned())
}

// Preserve indentation and line endings when the input is a review subject.
fn read_verbatim(arg: Option<String>, what: &str) -> Result<String> {
    let text = match arg.as_deref() {
        Some("-") | None => {
            if std::io::stdin().is_terminal() {
                return Err(exit(
                    USAGE,
                    format!("give the {what} as an argument, or pipe it on stdin"),
                ));
            }
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            s
        }
        Some(s) => s.to_string(),
    };
    if text.trim().is_empty() {
        return Err(exit(USAGE, format!("the {what} is empty")));
    }
    Ok(text)
}

fn read_context(paths: &[PathBuf]) -> Result<Vec<ContextDoc>> {
    paths
        .iter()
        .map(|p| {
            let text = std::fs::read_to_string(p)
                .with_context(|| format!("reading context {}", p.display()))?;
            Ok(ContextDoc {
                name: p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                text: util::truncate(&text, 100_000),
            })
        })
        .collect()
}

fn resolve_roster(cfg: &Config, flag: &[String]) -> Result<(Vec<String>, &'static str)> {
    let (roster, source) = if !flag.is_empty() {
        (flag.to_vec(), "--agents")
    } else if let Some(r) = &cfg.roster {
        (r.clone(), "configured roster")
    } else {
        (discover::auto_roster(cfg), "detected")
    };
    for id in &roster {
        cfg.agent(id)?;
    }
    if roster.len() < 2 {
        return Err(exit(
            NO_AGENTS,
            format!(
                "need at least two agents; the {source} has {}. Run `cadre agents` to see what is installed, then `cadre agents use <a> <b>`",
                if roster.is_empty() { "none".to_string() } else { roster.join(", ") }
            ),
        ));
    }
    Ok((roster, source))
}

fn cmd_debate(a: DebateArgs, json: bool) -> Result<i32> {
    guard_depth()?;
    let cfg = Config::load()?;
    let question = read_input(a.question, "question")?;
    let (roster, _) = resolve_roster(&cfg, &a.common.agents)?;
    let (judge, judge_source) = usage::resolve_judge(&cfg, a.judge, &roster);
    let mut limits = cfg.limits.clone();
    for pair in &a.limits {
        limits
            .set_pair(pair)
            .map_err(|e| exit(USAGE, format!("--limit {e}")))?;
    }
    if judge != "panel" {
        cfg.agent(&judge)?;
    }
    let inputs = DebateInputs {
        question,
        context: read_context(&a.common.context)?,
        agents: roster,
        rounds: a.rounds.unwrap_or(cfg.rounds),
        judge,
        judge_source,
        grounded: a.common.grounded,
        cwd: std::env::current_dir()?,
        timeout_secs: a.common.timeout.unwrap_or(cfg.timeout_secs),
        out: a
            .out
            .map(|o| std::env::current_dir().map(|c| c.join(&o)).unwrap_or(o)),
        length: a.length.unwrap_or(cfg.length),
        limits,
    };
    let store = Store::create(&RunInputs::Debate(inputs.clone()), json)?;
    finish_debate(&cfg, &store, &inputs, json)
}

fn finish_debate(cfg: &Config, store: &Store, inputs: &DebateInputs, json: bool) -> Result<i32> {
    let started = std::time::Instant::now();
    let (mut verdict, code) = debate::run(cfg, store, inputs)?;
    let elapsed = Some(started.elapsed().as_secs());
    let mut report = report::write(&store.dir, &verdict, &store.out_dir(), elapsed)?;
    if let Some(dest) = &inputs.out {
        report = report::write(&store.dir, &verdict, dest, elapsed)?;
    }
    verdict.movement = Some(bundle::derive_movement(Some(&store.dir), &verdict));
    verdict.files = vec![report.display().to_string()];
    let v = serde_json::to_value(&verdict)?;
    store.save_result(&v)?;
    print(&v, json, || {
        eprintln!();
        debate::print_human(&verdict, verdict.length)
    });
    Ok(code)
}

/// The recipe a name means: a built-in, else a user recipe folder.
fn find_recipe(
    name: &str,
) -> Result<(
    &'static dyn recipes::Recipe,
    Option<recipes::data::RecipeDef>,
)> {
    if let Some(r) = recipes::get(name) {
        return Ok((r, None));
    }
    match recipes::data::find(name)? {
        Some(def) => Ok((def.leak(), Some(def))),
        None => {
            let (mine, _) = recipes::data::list();
            let mut names: Vec<String> = recipes::NAMES.iter().map(|n| n.to_string()).collect();
            names.extend(mine.into_iter().map(|d| d.name));
            Err(exit(
                USAGE,
                format!(
                    "unknown recipe `{name}`; choose one of: {} (or give only a brief for a doc)",
                    names.join(", ")
                ),
            ))
        }
    }
}

/// The files to start from: each one's name (relative to the folder when it
/// is inside it) and text, and where it is.
fn read_from(paths: &[PathBuf], cwd: &Path) -> Result<(Vec<ContextDoc>, Vec<PathBuf>)> {
    let mut docs = Vec::new();
    let mut at = Vec::new();
    for p in paths {
        if p.as_os_str() == "-" {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text)?;
            docs.push(ContextDoc {
                name: "draft.md".into(),
                text,
            });
            continue;
        }
        let text = std::fs::read_to_string(p)
            .with_context(|| format!("reading --from {}", p.display()))?;
        let abs = std::fs::canonicalize(p).unwrap_or_else(|_| cwd.join(p));
        let real_cwd = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
        let name = abs
            .strip_prefix(&real_cwd)
            .ok()
            .map(|r| r.to_string_lossy().to_string())
            .filter(|r| edits::safe_rel(r).is_ok())
            .unwrap_or_else(|| {
                p.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "draft.md".into())
            });
        if docs.iter().any(|d: &ContextDoc| d.name == name) {
            return Err(exit(USAGE, format!("--from {name} is given twice")));
        }
        docs.push(ContextDoc { name, text });
        at.push(abs);
    }
    Ok((docs, at))
}

fn cmd_collab(a: CollabArgs, json: bool) -> Result<i32> {
    guard_depth()?;
    if a.args.first().map(String::as_str) == Some("revise") {
        return cmd_revise(a, json);
    }
    let cfg = Config::load()?;
    // `collab BRIEF` is a doc; `collab RECIPE [BRIEF]` names the recipe.
    let (name, brief_arg) = match a.args.as_slice() {
        [] => ("doc".to_string(), None),
        [one]
            if recipes::get(one).is_some()
                || (recipes::data::looks_like_name(one) && recipes::data::find(one)?.is_some()) =>
        {
            (one.clone(), None)
        }
        [one] => ("doc".to_string(), Some(one.clone())),
        [r, b] => (r.clone(), Some(b.clone())),
        _ => {
            return Err(exit(
                USAGE,
                "give a recipe and a brief, or only a brief; quote a brief with spaces",
            ))
        }
    };
    let (recipe, custom) = find_recipe(&name)?;
    let template = a
        .template
        .or_else(|| {
            if recipe.name() == "onepager" {
                cfg.template.clone()
            } else {
                None
            }
        })
        .or_else(|| {
            cfg.templates_dir
                .as_ref()
                .map(|d| d.join(format!("{}.html", recipe.name())))
                .filter(|p| p.exists())
        });
    if let Some(t) = &template {
        let text = std::fs::read_to_string(t)
            .with_context(|| format!("reading template {}", t.display()))?;
        recipes::check_template(recipe.name(), &text)
            .map_err(|e| exit(USAGE, format!("{}: {e}", t.display())))?;
    }
    if a.shell.is_some() && recipe.name() != "mock" {
        return Err(exit(USAGE, "--shell applies to `collab mock`"));
    }
    if a.mode.is_some() && recipe.name() != "onepager" {
        return Err(exit(USAGE, "--mode applies to `collab onepager`"));
    }
    if !a.from.is_empty() && !recipe.edits_files() {
        return Err(exit(
            USAGE,
            format!(
                "--from applies to doc, files and your own recipes; {} starts from a blank page",
                recipe.name()
            ),
        ));
    }
    if a.from.len() > 1 && recipe.name() != "files" {
        return Err(exit(
            USAGE,
            "give one --from file, or use `collab files` for several",
        ));
    }
    let rounds = a.rounds.or(cfg.collab_rounds);
    if let Some(r) = rounds {
        if r > collab::MAX_ROUNDS {
            return Err(exit(
                USAGE,
                format!("--rounds {r} is over the limit of {}", collab::MAX_ROUNDS),
            ));
        }
    }
    let format = if template.is_some() {
        Format::Html
    } else {
        a.format.unwrap_or(cfg.format)
    };
    let cwd = std::env::current_dir()?;
    let (from, from_paths) = read_from(&a.from, &cwd)?;
    if from.iter().any(|d| d.name == "draft.md") && brief_arg.is_none() {
        return Err(exit(USAGE, "with --from -, give the brief as an argument"));
    }
    let mut brief = if brief_arg.is_none() && !from.is_empty() && std::io::stdin().is_terminal() {
        format!(
            "Improve {} for its readers.",
            from.iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    } else {
        read_input(brief_arg.clone(), "brief")?
    };
    if let Some(sh) = a.shell {
        let (name, what) = match sh {
            ShellArg::Web => ("web", "a web app in a browser"),
            ShellArg::Desktop => ("desktop", "a native desktop app"),
            ShellArg::Mobile => ("mobile", "a phone app"),
        };
        brief.push_str(&format!("\n\nMock it as {what}: set shell to {name}."));
    }
    let out = a.out.map(|o| cwd.join(o));
    if let Some(dest) = &out {
        guard_sources(dest, recipe, &from, &from_paths)?;
    }
    let (roster, roster_source) = resolve_roster(&cfg, &a.common.agents)?;
    let lead = a
        .lead
        .or(cfg.lead.clone())
        .filter(|l| roster.contains(l))
        .unwrap_or_else(|| roster[0].clone());
    let inputs = CollabInputs {
        recipe: recipe.name().into(),
        brief,
        context: read_context(&a.common.context)?,
        agents: roster,
        lead,
        grounded: a.common.grounded,
        cwd,
        timeout_secs: a.common.timeout.unwrap_or(cfg.timeout_secs),
        format,
        template: template.map(|t| std::fs::canonicalize(&t).unwrap_or(t)),
        out,
        mode: a.mode,
        substitute: a.substitute,
        roster_source: Some(roster_source.into()),
        rounds,
        from,
        from_paths,
        parent: None,
        feedback: None,
        previous: None,
        parent_labels: Default::default(),
        custom,
    };
    let store = Store::create(&RunInputs::Collab(inputs.clone()), json)?;
    finish_collab(&cfg, &store, &inputs, json)
}

/// Refuses an --out that would write over a --from file: cadre never changes
/// its sources.
fn guard_sources(
    dest: &Path,
    recipe: &dyn recipes::Recipe,
    from: &[ContextDoc],
    at: &[PathBuf],
) -> Result<()> {
    let real_dest = std::fs::canonicalize(dest).unwrap_or_else(|_| dest.to_path_buf());
    for (d, src) in from.iter().zip(at) {
        let lands = if recipe.name() == "files" {
            real_dest.join(&d.name)
        } else {
            real_dest.join(Path::new(&d.name).file_name().unwrap_or_default())
        };
        if &lands == src {
            return Err(exit(
                USAGE,
                format!(
                    "--out {} would write over --from {}; cadre never changes its sources, so give --out another folder",
                    dest.display(),
                    d.name
                ),
            ));
        }
    }
    Ok(())
}

/// `collab revise RUN FEEDBACK`: one more critique-and-revision pass over a
/// finished collab, as a new run that names the one it revises. The old run
/// is only read.
fn cmd_revise(a: CollabArgs, json: bool) -> Result<i32> {
    let cfg = Config::load()?;
    let run = a.args.get(1).cloned().ok_or_else(|| {
        exit(
            USAGE,
            "give the run to revise: `cadre collab revise <run> \"feedback\"`",
        )
    })?;
    if !a.from.is_empty() || a.mode.is_some() || a.shell.is_some() {
        return Err(exit(
            USAGE,
            "--from, --mode and --shell do not apply to a revision; it starts from the run's result",
        ));
    }
    let dir = store::resolve(&run)?;
    let run_json: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("run.json"))?)?;
    let result: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("result.json")).map_err(|_| {
            exit(
                USAGE,
                format!(
                    "run {} has no result yet; `cadre resume {run}` finishes it",
                    dir.display()
                ),
            )
        })?,
    )?;
    let mut inputs = match serde_json::from_value::<RunInputs>(run_json["inputs"].clone())
        .map_err(|e| exit(USAGE, format!("run {} cannot be read: {e}", dir.display())))?
    {
        RunInputs::Collab(c) => c,
        RunInputs::Critique(_) => return Err(exit(USAGE, "only collab runs can be revised")),
        RunInputs::Debate(_) => {
            return Err(exit(
                USAGE,
                "a debate cannot be revised; `cadre rerun` runs it again",
            ))
        }
    };
    let feedback = read_input(a.args.get(2).cloned(), "feedback")?;
    let content: Value = serde_json::from_str(&std::fs::read_to_string(
        dir.join("out").join("content.json"),
    )?)?;
    let parent_id = run_json["id"].as_str().unwrap_or(&run).to_string();
    // An edited file is revised the same way: edits against it as it now reads.
    if !inputs.from.is_empty() {
        let mut files: Vec<ContextDoc> = inputs.from.clone();
        if inputs.recipe == "files" {
            for f in content["files"].as_array().into_iter().flatten() {
                let (Some(path), Some(text)) = (f["path"].as_str(), f["content"].as_str()) else {
                    continue;
                };
                match files.iter_mut().find(|d| d.name == path) {
                    Some(d) => d.text = text.to_string(),
                    None => files.push(ContextDoc {
                        name: path.to_string(),
                        text: text.to_string(),
                    }),
                }
            }
        } else if let Some(text) = content["text"].as_str() {
            if let Some(d) = files.first_mut() {
                d.text = text.to_string();
            }
        }
        inputs.from = files;
        inputs.previous = None;
    } else {
        inputs.previous = Some(content);
    }
    inputs.parent = Some(parent_id.clone());
    inputs.feedback = Some(feedback);
    inputs.parent_labels = result["participants"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some((
                p["agent"].as_str()?.to_string(),
                p["label"].as_str()?.to_string(),
            ))
        })
        .collect();
    if !a.common.agents.is_empty() {
        let (r, src) = resolve_roster(&cfg, &a.common.agents)?;
        inputs.agents = r;
        inputs.roster_source = Some(src.into());
    }
    match a.lead {
        Some(l) if !inputs.agents.contains(&l) => {
            return Err(exit(
                USAGE,
                format!(
                    "--lead {l} is not one of the agents: {}",
                    inputs.agents.join(", ")
                ),
            ))
        }
        Some(l) => inputs.lead = l,
        None if !inputs.agents.contains(&inputs.lead) => inputs.lead = inputs.agents[0].clone(),
        None => {}
    }
    if let Some(r) = a.rounds {
        if r > collab::MAX_ROUNDS {
            return Err(exit(
                USAGE,
                format!("--rounds {r} is over the limit of {}", collab::MAX_ROUNDS),
            ));
        }
        inputs.rounds = Some(r);
    }
    if let Some(f) = a.format {
        inputs.format = f;
    }
    if let Some(t) = a.template {
        inputs.template = Some(std::fs::canonicalize(&t).unwrap_or(t));
        inputs.format = Format::Html;
    } else if inputs.template.as_ref().is_some_and(|t| !t.exists()) {
        inputs.template = None;
    }
    if a.common.grounded {
        inputs.grounded = true;
    }
    if let Some(t) = a.common.timeout {
        inputs.timeout_secs = t;
    }
    if !a.common.context.is_empty() {
        inputs.context.extend(read_context(&a.common.context)?);
    }
    inputs.substitute = inputs.substitute || a.substitute;
    inputs.out = a
        .out
        .map(|o| std::env::current_dir().map(|c| c.join(&o)).unwrap_or(o));
    let store = Store::create(&RunInputs::Collab(inputs.clone()), json)?;
    store.note(format!("a revision of {parent_id}"));
    finish_collab(&cfg, &store, &inputs, json)
}

fn cmd_recipes(sub: Option<RecipesCmd>, json: bool) -> Result<i32> {
    match sub {
        None => {
            let (mine, errors) = recipes::data::list();
            let mut rows: Vec<Value> = recipes::NAMES
                .iter()
                .map(|n| {
                    let r = recipes::get(n).expect("built-in");
                    json!({"name": n, "scope": "built-in", "describe": r.describe(), "from": r.edits_files()})
                })
                .collect();
            for d in &mine {
                rows.push(json!({"name": d.name, "scope": d.scope, "describe": d.describe, "from": true, "source": d.source}));
            }
            let v = json!({"schemaVersion": store::SCHEMA_VERSION, "recipes": rows, "errors": errors, "dirs": recipes::data::dirs().iter().map(|(d, s)| json!({"dir": d, "scope": s})).collect::<Vec<_>>()});
            print(&v, json, || {
                for r in &rows {
                    println!(
                        "{:<16} {:<9} {}",
                        r["name"].as_str().unwrap_or(""),
                        r["scope"].as_str().unwrap_or(""),
                        r["describe"].as_str().unwrap_or("")
                    );
                }
                for e in &errors {
                    println!("! {e}");
                }
                println!("\nYour recipes live in:");
                for (d, s) in recipes::data::dirs() {
                    println!("  {s:<8} {}", d.display());
                }
                println!("Start one with `cadre recipes export <name>`.");
            });
            Ok(if errors.is_empty() { 0 } else { USAGE })
        }
        Some(RecipesCmd::Export { name, dir, force }) => {
            let root = dir.unwrap_or_else(|| PathBuf::from(".cadre").join("recipes"));
            let files = recipes::data::export(&root, &name, force)?;
            let v = json!({"schemaVersion": store::SCHEMA_VERSION, "recipe": name, "files": files});
            print(&v, json, || {
                for f in &files {
                    println!("{}", f.display());
                }
                println!("\nEdit recipe.toml, then run `cadre collab {name} \"<brief>\"`.");
            });
            Ok(0)
        }
    }
}

fn finish_collab(cfg: &Config, store: &Store, inputs: &CollabInputs, json: bool) -> Result<i32> {
    let (result, code) = collab::run(cfg, store, inputs)?;
    let v = serde_json::to_value(&result)?;
    store.save_result(&v)?;
    print(&v, json, || {
        eprintln!();
        collab::print_human(&result)
    });
    Ok(code)
}

fn cmd_templates_export(dir: Option<PathBuf>, force: bool, json: bool) -> Result<i32> {
    let dir = dir.unwrap_or_else(|| PathBuf::from("cadre-templates"));
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let mut files = Vec::new();
    for name in recipes::TEMPLATES {
        let path = dir.join(format!("{name}.html"));
        if path.exists() && !force {
            return Err(exit(
                USAGE,
                format!("{} exists; pass --force to overwrite it", path.display()),
            ));
        }
        files.push(path);
    }
    for (name, path) in recipes::TEMPLATES.iter().zip(&files) {
        std::fs::write(path, recipes::builtin_template(name).expect("built-in"))?;
    }
    let abs = std::fs::canonicalize(&dir).unwrap_or(dir);
    let v = json!({"schemaVersion": store::SCHEMA_VERSION, "files": files, "dir": abs});
    print(&v, json, || {
        for f in &files {
            println!("{}", f.display());
        }
        println!(
            "\nEdit the tokens at the top of each file, then add this to your config:\n  templates_dir = \"{}\"",
            abs.display()
        );
    });
    Ok(0)
}

fn cmd_resume(run: &str, json: bool) -> Result<i32> {
    guard_depth()?;
    let cfg = Config::load()?;
    let store = Store::open(run, json)?;
    store.note("resuming; finished turns are replayed from disk");
    match store.inputs()? {
        RunInputs::Critique(i) => critique::finish(&cfg, &store, &i, json),
        RunInputs::Debate(i) => finish_debate(&cfg, &store, &i, json),
        RunInputs::Collab(i) => finish_collab(&cfg, &store, &i, json),
    }
}

/// A new run of a previous workflow with its saved material, context and
/// folder, with the settings it ran under except those given here.
fn cmd_rerun(a: RerunArgs, json: bool) -> Result<i32> {
    guard_depth()?;
    let cfg = Config::load()?;
    let dir = store::resolve(&a.run)?;
    let run: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("run.json"))?)?;
    let inputs: RunInputs = serde_json::from_value(run["inputs"].clone())
        .map_err(|e| exit(USAGE, format!("run {} cannot be read: {e}", dir.display())))?;
    let mut inputs = match inputs {
        RunInputs::Critique(i) => return critique::rerun(&cfg, a, i, json),
        RunInputs::Debate(d) => d,
        RunInputs::Collab(c) => return rerun_collab(&cfg, a, c, &run, json),
    };
    if a.lead.is_some() || a.mode.is_some() || a.substitute {
        return Err(exit(
            USAGE,
            "--lead, --mode and --substitute apply to collab runs; a debate has a judge",
        ));
    }
    if !a.agents.is_empty() {
        inputs.agents = resolve_roster(&cfg, &a.agents)?.0;
    }
    if let Some(r) = a.rounds {
        inputs.rounds = r;
    }
    if let Some(j) = a.judge {
        if j != "panel" {
            cfg.agent(&j)?;
        }
        inputs.judge = j;
        inputs.judge_source = "chosen with --judge".into();
    }
    if let Some(l) = a.length {
        inputs.length = l;
    }
    for pair in &a.limits {
        inputs
            .limits
            .set_pair(pair)
            .map_err(|e| exit(USAGE, format!("--limit {e}")))?;
    }
    if a.grounded || a.ungrounded {
        inputs.grounded = a.grounded;
    }
    if let Some(t) = a.timeout {
        inputs.timeout_secs = t;
    }
    if inputs.grounded && !inputs.cwd.is_dir() {
        return Err(exit(
            USAGE,
            format!(
                "the run read {}, which is gone; rerun it with --ungrounded",
                inputs.cwd.display()
            ),
        ));
    }
    inputs.out = None;
    let store = Store::create(&RunInputs::Debate(inputs.clone()), json)?;
    store.note(format!("a rerun of {}", run["id"].as_str().unwrap_or("")));
    finish_debate(&cfg, &store, &inputs, json)
}

/// A new run of an old collab: its recipe, brief, context and folder, with
/// the agents, lead, folder access and timeout it ran under unless given.
fn rerun_collab(
    cfg: &Config,
    a: RerunArgs,
    mut inputs: CollabInputs,
    run: &Value,
    json: bool,
) -> Result<i32> {
    if a.rounds.is_some() || a.judge.is_some() || a.length.is_some() || !a.limits.is_empty() {
        return Err(exit(
            USAGE,
            "--rounds, --judge, --length and --limit apply to debates; a collab rerun takes --agents, --lead, --grounded and --timeout",
        ));
    }
    if !a.agents.is_empty() {
        let (r, src) = resolve_roster(cfg, &a.agents)?;
        inputs.agents = r;
        inputs.roster_source = Some(src.into());
    }
    if let Some(m) = a.mode {
        if inputs.recipe != "onepager" {
            return Err(exit(USAGE, "--mode applies to `collab onepager`"));
        }
        inputs.mode = Some(m);
    }
    if a.substitute {
        inputs.substitute = true;
    }
    match a.lead {
        Some(l) if !inputs.agents.contains(&l) => {
            return Err(exit(
                USAGE,
                format!(
                    "--lead {l} is not one of the agents: {}",
                    inputs.agents.join(", ")
                ),
            ))
        }
        Some(l) => inputs.lead = l,
        None if !inputs.agents.contains(&inputs.lead) => inputs.lead = inputs.agents[0].clone(),
        None => {}
    }
    if a.grounded || a.ungrounded {
        inputs.grounded = a.grounded;
    }
    if let Some(t) = a.timeout {
        inputs.timeout_secs = t;
    }
    if inputs.grounded && !inputs.cwd.is_dir() {
        return Err(exit(
            USAGE,
            format!(
                "the run read {}, which is gone; rerun it with --ungrounded",
                inputs.cwd.display()
            ),
        ));
    }
    // A template that has gone since gives way to the built-in one.
    let gone = inputs.template.as_ref().filter(|t| !t.exists()).cloned();
    if gone.is_some() {
        inputs.template = None;
    }
    inputs.out = None;
    let store = Store::create(&RunInputs::Collab(inputs.clone()), json)?;
    store.note(format!("a rerun of {}", run["id"].as_str().unwrap_or("")));
    if let Some(t) = gone {
        store.note(format!(
            "{} is gone; using the built-in template",
            t.display()
        ));
    }
    finish_collab(cfg, &store, &inputs, json)
}

fn cmd_show(
    run: &str,
    length: Option<Length>,
    format: Option<Format>,
    template: Option<PathBuf>,
    out: Option<PathBuf>,
    json: bool,
) -> Result<i32> {
    let dir = store::resolve(run)?;
    let text = std::fs::read_to_string(dir.join("result.json")).map_err(|_| {
        exit(
            USAGE,
            format!(
                "run {} has no result yet; `cadre resume {run}` finishes it",
                dir.display()
            ),
        )
    })?;
    let v: Value = serde_json::from_str(&text)?;
    if v["kind"] == "critique" {
        if template.is_some() {
            return Err(exit(
                USAGE,
                "critique uses its built-in viewer and takes no --template",
            ));
        }
        return critique::show(&dir, v, length, format, out, json);
    }
    if v["kind"] == "debate" {
        let rerender = length.is_some() || format.is_some() || out.is_some();
        if template.is_some() {
            return Err(exit(
                USAGE,
                "--template applies to one-pager and mock runs; a debate re-renders with --length and --format",
            ));
        }
        let mut verdict: debate::Verdict = match serde_json::from_value(v.clone()) {
            Ok(verdict) => verdict,
            Err(_) if !rerender => {
                print(&v, json, || {
                    println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default())
                });
                return Ok(0);
            }
            Err(e) => {
                return Err(exit(
                    USAGE,
                    format!(
                    "run {} was made by an older cadre (schema {}) and cannot be re-rendered: {e}",
                    dir.display(),
                    v["schemaVersion"]
                ),
                ))
            }
        };
        if rerender {
            verdict.length = length.unwrap_or(verdict.length);
            let dest = out.unwrap_or_else(|| dir.join("out"));
            let path = match format {
                Some(Format::Md) => report::write_md(&dir, &verdict, &dest)?,
                _ => report::write(&dir, &verdict, &dest, None)?,
            };
            verdict.files = vec![path.display().to_string()];
        }
        if verdict.movement.is_none() {
            verdict.movement = Some(bundle::derive_movement(Some(&dir), &verdict));
        }
        let shown = serde_json::to_value(&verdict)?;
        print(&shown, json, || {
            debate::print_human(&verdict, verdict.length)
        });
        return Ok(0);
    }
    if format.is_some() || template.is_some() {
        let recipe = v["recipe"].as_str().unwrap_or("");
        let r = recipes::for_run(&dir, recipe).ok_or_else(|| {
            exit(
                USAGE,
                format!("run {} uses an unknown recipe `{recipe}`", dir.display()),
            )
        })?;
        if recipe == "epic"
            || (template.is_some() && (format == Some(Format::Md) || recipe == "files"))
        {
            return Err(exit(
                USAGE,
                "--format applies to debate and page runs (not epics), and --template to doc, one-pager, mock and user-recipe pages in HTML",
            ));
        }
        if let Some(t) = &template {
            let tt = std::fs::read_to_string(t)?;
            recipes::check_template(recipe, &tt).map_err(|e| exit(USAGE, e))?;
        }
        let content: Value = serde_json::from_str(&std::fs::read_to_string(
            dir.join("out").join("content.json"),
        )?)?;
        let opts = recipes::EmitOpts::for_run(&dir, &v, format.unwrap_or(Format::Html), template);
        let dest = out.unwrap_or_else(|| dir.join("out"));
        std::fs::create_dir_all(&dest)?;
        let files = if opts.format == Format::Md {
            let md = r
                .markdown(&content, &opts)
                .ok_or_else(|| exit(USAGE, format!("a {recipe} has no Markdown form")))?;
            let path = dest.join(format!("{}.md", r.stem()));
            std::fs::write(&path, md)?;
            vec![path]
        } else {
            r.emit(&content, &dest, &opts)?
        };
        let r = json!({"schemaVersion": store::SCHEMA_VERSION, "files": files});
        print(&r, json, || {
            for f in &files {
                println!("{}", f.display());
            }
        });
        return Ok(0);
    }
    print(&v, json, || match v["kind"].as_str() {
        Some("collab") => {
            if let Ok(r) = serde_json::from_value::<collab::CollabResult>(v.clone()) {
                collab::print_human(&r)
            }
        }
        _ => println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default()),
    });
    Ok(0)
}

fn cmd_runs(limit: usize, json: bool) -> Result<i32> {
    let mut ids: Vec<String> = std::fs::read_dir(store::runs_dir())
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids.reverse();
    ids.truncate(limit);
    let rows: Vec<Value> = ids
        .iter()
        .map(|id| {
            let dir = store::runs_dir().join(id);
            let run: Value = std::fs::read_to_string(dir.join("run.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
            let result: Option<Value> = std::fs::read_to_string(dir.join("result.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
            let i = &run["inputs"];
            let subject = if i["kind"] == "critique" {
                i["source_run"].as_str().or_else(|| match i["sources"][0]["name"].as_str() {
                    Some("inline" | "stdin") => i["sources"][0]["text"].as_str(),
                    other => other,
                })
            } else { i["question"].as_str().or(i["brief"].as_str()) }.unwrap_or("");
            let summary = result.as_ref().map(|r| match r["kind"].as_str() {
                Some("critique") => format!("{} takeaways, {} failed checks", r["report"]["takeaways"].as_array().map_or(0, Vec::len), r["remaining_failures"].as_array().map_or(0, Vec::len)),
                Some("debate") => r["winner"]["agent"].as_str().map(|a| format!("winner {a}")).unwrap_or_else(|| r["outcome"].as_str().unwrap_or("").to_string()),
                _ => r["files"].as_array().map(|f| format!("{} files", f.len())).unwrap_or_default(),
            });
            json!({"id": id, "kind": i["kind"], "recipe": i["recipe"], "subject": subject, "finished": result.is_some(), "summary": summary})
        })
        .collect();
    let v = json!({"schemaVersion": store::SCHEMA_VERSION, "runs": rows});
    print(&v, json, || {
        if rows.is_empty() {
            println!("No runs yet.");
        }
        for r in &rows {
            let kind = match r["recipe"].as_str() {
                Some(rc) => format!("collab {rc}"),
                None => r["kind"].as_str().unwrap_or("").to_string(),
            };
            println!(
                "{}  {:<16} {:<22} {}",
                r["id"].as_str().unwrap_or(""),
                kind,
                r["summary"].as_str().unwrap_or("unfinished"),
                util::truncate(
                    r["subject"]
                        .as_str()
                        .unwrap_or("")
                        .lines()
                        .next()
                        .unwrap_or(""),
                    60
                )
            );
        }
    });
    Ok(0)
}

/// Agents worth showing without `--all`: usable here, in the roster, or set up in a config file.
fn relevant(cfg: &Config, roster: &[String], s: &discover::Status) -> bool {
    s.usable
        || s.installed
        || cfg.user_defined.contains(&s.name)
        || roster
            .iter()
            .any(|r| r.split(':').next() == Some(s.name.as_str()))
}

fn cmd_agents(sub: Option<AgentsCmd>, all: bool, json: bool) -> Result<i32> {
    let cfg = Config::load()?;
    match sub {
        None => {
            let mut st = discover::all(&cfg, true);
            st.sort_by_key(|s| (s.group, !s.usable, s.name.clone()));
            let roster = cfg
                .roster
                .clone()
                .unwrap_or_else(|| discover::auto_roster_from(&cfg, &st));
            let (judge, source) = if roster.is_empty() {
                (String::new(), String::new())
            } else {
                usage::resolve_judge(&cfg, None, &roster)
            };
            let v = json!({
                "schemaVersion": store::SCHEMA_VERSION, "agents": st, "roster": roster,
                "roster_source": if cfg.roster.is_some() { "config" } else { "detected" },
                "judge": judge, "judge_source": source, "config": cfg.user_path,
            });
            print(&v, json, || {
                let shown: Vec<&discover::Status> = st
                    .iter()
                    .filter(|s| all || relevant(&cfg, &roster, s))
                    .collect();
                let width = shown.iter().map(|s| s.name.len()).max().unwrap_or(8).max(8);
                let mut group = None;
                for s in &shown {
                    if group != Some(s.group) {
                        if group.is_some() {
                            println!();
                        }
                        println!("{}", s.group.title());
                        group = Some(s.group);
                    }
                    let mark = if s.usable { "✓" } else { "·" };
                    let mut line = format!(
                        "  {mark} {:<width$} {}",
                        s.name,
                        s.version.clone().unwrap_or_default()
                    );
                    if let Some(n) = s.recent_sessions {
                        line.push_str(&format!("  ({n} sessions in 30 days)"));
                    }
                    if !s.verified_preset {
                        line.push_str("  [unverified preset]");
                    }
                    println!("{}", line.trim_end());
                    let pad = " ".repeat(width + 5);
                    if all && !s.description.is_empty() && !s.usable {
                        println!("{pad}{}", s.description);
                    }
                    if !s.models.is_empty() {
                        println!("{pad}models: {}", s.models.join(", "));
                    }
                    if s.usable && s.needs_model {
                        println!("{pad}use as {}:<model>", s.name);
                    }
                    if let Some(r) = &s.reason {
                        println!(
                            "{pad}{r}{}",
                            s.fix
                                .as_ref()
                                .map(|f| format!(" — {f}"))
                                .unwrap_or_default()
                        );
                    }
                }
                let hidden = st.len() - shown.len();
                if hidden > 0 {
                    if shown.is_empty() {
                        println!("No agent is usable here yet.");
                    }
                    println!(
                        "\n{hidden} more built in and not set up here: `cadre agents --all` lists them, `cadre doctor --all` says how to set each up."
                    );
                }
                println!(
                    "\nRoster ({}): {}",
                    if cfg.roster.is_some() {
                        "configured"
                    } else {
                        "detected"
                    },
                    if roster.is_empty() {
                        "none".into()
                    } else {
                        roster.join(", ")
                    }
                );
                if !judge.is_empty() {
                    println!("Judge: {judge} — {source}");
                }
                println!("Config: {}", cfg.user_path.display());
            });
            Ok(0)
        }
        Some(AgentsCmd::Use { agents }) => {
            let agents: Vec<String> = agents.iter().flat_map(|a| config::split_list(a)).collect();
            for a in &agents {
                cfg.agent(a)?;
            }
            if agents.len() < 2 {
                return Err(exit(USAGE, "a roster needs at least two agents"));
            }
            set_top_level(&cfg.user_path, "roster", &toml_list(&agents))?;
            print(
                &json!({"schemaVersion": store::SCHEMA_VERSION, "roster": agents}),
                json,
                || println!("Roster: {}", agents.join(", ")),
            );
            Ok(0)
        }
        Some(AgentsCmd::Judge { judge }) => {
            if judge != "panel" {
                cfg.agent(&judge)?;
            }
            set_top_level(
                &cfg.user_path,
                "judge",
                &toml::Value::String(judge.clone()).to_string(),
            )?;
            print(
                &json!({"schemaVersion": store::SCHEMA_VERSION, "judge": judge}),
                json,
                || println!("Judge: {judge}"),
            );
            Ok(0)
        }
        Some(AgentsCmd::Test { agent }) => {
            let a = cfg.agent(&agent)?;
            let scratch = store::root().join("test").join(util::hex(6));
            if !json {
                eprintln!("Testing {} (three small calls)…", a.id());
            }
            let report = discover::test(
                &a,
                std::time::Duration::from_secs(cfg.timeout_secs.min(300)),
                &scratch,
            );
            let _ = std::fs::remove_dir_all(&scratch);
            let v = serde_json::to_value(&report)?;
            print(&v, json, || {
                for c in &report.checks {
                    println!(
                        "{} {:<34} {:>6.1}s  {}",
                        if c.pass { "✓" } else { "✗" },
                        c.name,
                        c.duration_ms as f64 / 1000.0,
                        c.detail
                    );
                }
                println!(
                    "\n{} {}{}",
                    report.agent,
                    if report.passed { "passes" } else { "fails" },
                    report
                        .model
                        .as_ref()
                        .map(|m| format!(" (model {m})"))
                        .unwrap_or_default()
                );
            });
            Ok(if report.passed { 0 } else { exit::FAILED })
        }
        Some(AgentsCmd::Rank) => {
            let r = usage::rank(&cfg);
            let v = json!({"schemaVersion": store::SCHEMA_VERSION, "window_days": 30, "ranking": r.iter().map(|(a, n)| json!({"agent": a, "sessions": n})).collect::<Vec<_>>()});
            print(&v, json, || {
                if r.is_empty() {
                    println!("No session history found for any installed agent.");
                }
                for (a, n) in &r {
                    println!("{a:<11} {n} sessions in the last 30 days");
                }
            });
            Ok(0)
        }
    }
}

fn cmd_doctor(all: bool, json: bool) -> Result<i32> {
    let cfg = Config::load()?;
    let mut st = discover::all(&cfg, false);
    st.sort_by_key(|s| (s.group, s.name.clone()));
    let problems: Vec<&discover::Status> = st
        .iter()
        .filter(|s| !s.usable || !s.verified_preset)
        .collect();
    let roster = cfg
        .roster
        .clone()
        .unwrap_or_else(|| discover::auto_roster_from(&cfg, &st));
    let roster_source = if cfg.roster.is_some() {
        "config"
    } else {
        "detected"
    };
    let usable_agents: Vec<Value> = st
        .iter()
        .filter(|s| s.usable)
        .map(|s| {
            let reason = discover::roster_exclusion_reason(&cfg, s, &roster);
            json!({
                "name": s.name,
                "in_roster": reason.is_none(),
                "verified_preset": s.verified_preset,
                "reason": reason,
            })
        })
        .collect();
    let outside = discover::outside_roster(&st, &roster);
    let v = json!({
        "schemaVersion": store::SCHEMA_VERSION,
        "usable": st.iter().filter(|s| s.usable).map(|s| &s.name).collect::<Vec<_>>(),
        "usable_agents": usable_agents,
        "problems": problems,
        "roster": roster,
        "roster_source": roster_source,
        "outside_roster": outside,
    });
    print(&v, json, || {
        let usable: Vec<&str> = st
            .iter()
            .filter(|s| s.usable)
            .map(|s| s.name.as_str())
            .collect();
        println!(
            "Usable ({}): {}",
            usable.len(),
            if usable.is_empty() {
                "none".into()
            } else {
                usable.join(", ")
            }
        );
        let (detail, rest): (Vec<&&discover::Status>, Vec<&&discover::Status>) = problems
            .iter()
            .partition(|s| all || relevant(&cfg, &roster, s));
        let mut group = None;
        for s in &detail {
            if group != Some(s.group) {
                println!("\n{}", s.group.title());
                group = Some(s.group);
            }
            println!(
                "- {}: {}{}",
                s.name,
                s.reason.clone().unwrap_or_default(),
                s.fix
                    .as_ref()
                    .map(|f| format!("\n    fix: {f}"))
                    .unwrap_or_default()
            );
        }
        if !rest.is_empty() {
            println!("\nNot set up here (`cadre doctor --all` gives the fix for each):");
            let mut groups: Vec<agent::Group> = rest.iter().map(|s| s.group).collect();
            groups.dedup();
            for g in groups {
                let names: Vec<&str> = rest
                    .iter()
                    .filter(|s| s.group == g)
                    .map(|s| s.name.as_str())
                    .collect();
                println!("  {}: {}", g.title(), names.join(", "));
            }
        }
        if roster.len() < 2 {
            println!("\nYou need at least two usable agents to run cadre.");
        } else {
            println!(
                "\nRoster ({}, {roster_source}): {}",
                roster.len(),
                roster.join(", ")
            );
            if !outside.is_empty() {
                println!(
                    "Outside roster (usable): {} (add with --agents or `cadre agents use`)",
                    outside.join(", ")
                );
            }
        }
    });
    Ok(if roster.len() < 2 { NO_AGENTS } else { 0 })
}

fn cmd_init(force: bool, json: bool) -> Result<i32> {
    let cfg = Config::load()?;
    let path = cfg.user_path.clone();
    if path.exists() && !force {
        print(
            &json!({"schemaVersion": store::SCHEMA_VERSION, "config": path, "written": false}),
            json,
            || {
                println!(
                    "{} already exists; `cadre init --force` rewrites it.",
                    path.display()
                )
            },
        );
        return Ok(0);
    }
    let roster = discover::auto_roster(&cfg);
    let rank = usage::rank(&cfg);
    let judge = rank
        .first()
        .map(|(a, _)| a.clone())
        .or_else(|| roster.first().cloned());
    let counts = rank
        .iter()
        .map(|(a, n)| format!("{a} {n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut text = String::from("# cadre configuration. `cadre agents` shows what is installed; `cadre prime` is the short guide.\n\n");
    text.push_str(&format!("roster = {}\n", toml_list(&roster)));
    match &judge {
        Some(j) => {
            text.push_str(&format!(
                "# The judge defaults to your most-used agent{}. `panel` has every participant judge and none score itself.\njudge = {}\n",
                if counts.is_empty() { String::new() } else { format!(" (sessions in the last 30 days: {counts})") },
                toml::Value::String(j.clone())
            ));
        }
        None => text.push_str("# judge = \"claude\"   # or \"panel\"\n"),
    }
    text.push_str("rounds = 1\ntimeout_secs = 600\nformat = \"html\"   # collab pages: html, or md for Markdown\n# collab_rounds = 1   # most fix rounds after a collab's checks (0 to 3)\n# templates_dir = \"~/cadre-templates\"   # your onepager.html and mock.html (cadre templates export)\n\n");
    text.push_str("# How much of a debate's result to show: short (the decision and its paragraph, three\n# arguments, one counterargument), page (the whole brief and the scores) or full (every turn too).\n# length = \"page\"\n\n");
    text.push_str("# Word limits for debate answers, and how many items a list may hold. An answer over\n# a limit is sent back once, then cut at a sentence. 0 turns a limit off. These are the\n# defaults; uncomment one to change it, or use `--limit key=n` for one run.\n# [limits]\n");
    let defaults = toml::to_string(&limits::Limits::default()).unwrap_or_default();
    for line in defaults.lines() {
        text.push_str(&format!("# {line}\n"));
    }
    text.push('\n');
    text.push_str("# Add any agent. The prompt goes on stdin unless an arg contains {prompt}.\n# [agents.my-agent]\n# kind = \"exec\"\n# command = \"my-agent\"\n# args = [\"--print\"]\n#\n# Or a model server. api is \"openai\", \"ollama\" or \"anthropic\"; a key is read from the\n# environment variable api_key_env names and never stored here.\n# [agents.my-server]\n# kind = \"http\"\n# api = \"openai\"\n# base_url = \"http://localhost:8000/v1\"\n# requires_model = true\n# api_key_env = \"MY_SERVER_KEY\"\n#\n# `cadre agents --all` lists the built-in presets (CLIs, local servers, hosted APIs);\n# docs/presets.md in the cadre repository describes each.\n");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, &text)?;
    print(
        &json!({"schemaVersion": store::SCHEMA_VERSION, "config": path, "written": true, "roster": roster, "judge": judge}),
        json,
        || {
            println!("Wrote {}", path.display());
            println!(
                "Roster: {}",
                if roster.is_empty() {
                    "none detected".into()
                } else {
                    roster.join(", ")
                }
            );
            if let Some(j) = &judge {
                println!(
                    "Judge: {j}{}",
                    if counts.is_empty() {
                        String::new()
                    } else {
                        format!(" (sessions in 30 days: {counts})")
                    }
                );
            }
        },
    );
    Ok(0)
}

fn output_schema(name: SchemaName) -> Value {
    let any = json!({});
    let str_ = json!({"type": "string"});
    let strs = json!({"type": "array", "items": {"type": "string"}});
    let nullable = json!({"type": ["string", "null"]});
    let agent_ref = json!({"type": ["object", "null"], "properties": {"agent": str_, "model": nullable, "label": str_}});
    match name {
        SchemaName::Critique => critique::schema(),
        SchemaName::Verdict => json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "title": "cadre debate verdict",
            "type": "object",
            "required": ["schemaVersion", "run", "kind", "question", "question_summary", "outcome", "winner", "decision", "detail", "arguments", "counterarguments", "scores", "judge", "participants", "length", "limits"],
            "properties": {
                "schemaVersion": {"const": store::SCHEMA_VERSION},
                "run": str_, "kind": {"const": "debate"}, "question": str_, "question_summary": str_,
                "outcome": {"enum": ["winner", "consensus", "tie"]},
                "winner": agent_ref,
                "decision": str_, "detail": str_,
                "arguments": {"type": "array", "items": {"type": "object", "required": ["point", "by"], "properties": {"point": str_, "by": {"type": "array", "items": agent_ref}}}},
                "counterarguments": {"type": "array", "items": {"type": "object", "required": ["point", "by", "response", "status"], "properties": {
                    "point": str_, "by": {"type": "array", "items": agent_ref}, "response": str_, "status": {"enum": ["answered", "open"]}}}},
                "conceded": strs,
                "length": {"enum": ["short", "page", "full"]},
                "limits": {"type": "object", "additionalProperties": {"type": "integer", "minimum": 0}},
                "scores": {"type": "array", "items": {"type": "object", "properties": {
                    "agent": str_, "model": nullable, "label": str_, "total": {"type": "number"},
                    "evidence": {"type": "number"}, "logic": {"type": "number"}, "objection": {"type": "number"},
                    "practicality": {"type": "number"}, "reason": str_}}},
                "judge": {"type": "object", "properties": {"agent": str_, "model": nullable, "mode": {"enum": ["single", "panel"]}, "source": str_, "was_participant": {"type": "boolean"}}},
                "participants": {"type": "array", "items": {"type": "object", "properties": {
                    "label": str_, "agent": str_, "model": nullable, "final_position": str_,
                    "final_stance": {"enum": ["hold", "revise", "concede", null]}, "degraded": {"type": "boolean"}, "failed": nullable}}},
                "movement": {"type": ["object", "null"]},
                "rounds_run": {"type": "integer"}, "files": strs, "run_dir": str_
            }
        }),
        SchemaName::Collab => {
            let labels = json!({"type": "array", "items": {"type": "string"}, "description": "participant letters"});
            let edit = json!({"type": "object", "properties": {
                "id": str_, "agent": str_, "label": str_, "file": str_, "find": str_, "replace": str_, "why": str_,
                "status": {"enum": ["applied", "rejected", "conflict", "failed"]}, "reason": str_}});
            let standing = json!({"type": "object", "properties": {
                "label": str_, "agent": str_, "score": {"type": "integer"}, "passes": {"type": "integer"},
                "rank": {"type": "integer"}, "fused": {"type": "boolean"}}});
            let participant = json!({"type": "object", "properties": {
                "label": str_, "agent": str_, "model": nullable, "model_reason": nullable,
                "draft": str_, "draft_file": nullable, "retried": {"type": "boolean"}, "substituted_for": nullable}});
            json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "title": "cadre collaboration result",
                "type": "object",
                "required": ["schemaVersion", "run", "kind", "recipe", "mode", "roster", "usable", "outside_roster", "lead", "participants", "files", "content", "content_file", "checks", "judges", "fixed", "max_rounds", "stop_reason", "remaining_failures"],
                "properties": {
                    "schemaVersion": {"const": store::SCHEMA_VERSION},
                    "run": str_, "kind": {"const": "collab"},
                    "recipe": {"type": "string", "description": "doc, onepager, mock, epic, files, or a user recipe's name"},
                    "mode": {"enum": ["fresh", "edit", "revise"]}, "brief": str_,
                    "roster": strs, "roster_source": str_, "usable": strs, "outside_roster": strs,
                    "lead": agent_ref,
                    "participants": {"type": "array", "items": participant},
                    "files": strs,
                    "content": any,
                    "content_file": str_,
                    "provenance": {"type": "array", "items": {"type": "object", "properties": {"element": str_, "from": strs, "labels": labels}}},
                    "rankings": {"type": "array", "items": {"type": "object", "properties": {"by": str_, "label": str_, "order": strs, "order_labels": labels}}},
                    "standings": {"type": "array", "items": standing},
                    "overruled": {"type": "array", "items": {"type": "object", "properties": {"view": str_, "from": strs, "labels": labels, "why": str_}}},
                    "edits": {"type": "array", "items": edit},
                    "from": strs,
                    "judges": strs,
                    "checks": {"type": "array", "items": {"type": "object", "properties": {"check": str_, "by": str_, "failed_by": strs, "reasons": strs}}},
                    "fixed": {"type": "boolean"}, "fix_attempted": {"type": "boolean"},
                    "rounds_used": {"type": "integer"}, "max_rounds": {"type": "integer", "minimum": 0, "maximum": collab::MAX_ROUNDS},
                    "stop_reason": {"enum": ["passed", "cap", "unchanged", "fix_failed", "no_rounds"]},
                    "remaining_failures": strs,
                    "parent_run": str_, "feedback": str_,
                    "run_dir": str_
                }
            })
        }
        SchemaName::Event => json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "title": "cadre progress event (one per line on stderr with --json, and in events.ndjson)",
            "type": "object",
            "required": ["schemaVersion", "run", "ts", "type"],
            "properties": {
                "schemaVersion": {"const": store::SCHEMA_VERSION}, "run": str_, "ts": str_,
                "type": {"enum": ["run_started", "phase_started", "turn_started", "turn_finished", "turn_failed", "phase_finished", "note", "run_finished"]},
                "kind": {"enum": ["debate","collab","critique"]},
                "phase": {"type": "string", "description": "critique: review, challenge.N, defence.N, synthesis, check, fix, check.2. debate: opening, rebuttal.N, judge; collab: draft, critique, synthesis, convert, propose, review, decide, check[.N], fix[.N]"},
                "agent": str_, "label": str_, "agents": strs, "mode": {"enum": ["fresh", "edit", "revise"]}, "max_rounds": {"type": "integer"}, "rounds_used": {"type": "integer"}, "stop_reason": str_,
                "roster": strs, "roster_source": str_, "usable": strs, "outside_roster": strs,
                "duration_ms": {"type": "integer"}, "cached": {"type": "boolean"}, "degraded": {"type": "boolean"}, "repaired": {"type": "boolean"}, "trimmed": {"type": "boolean"},
                "class": {"enum": ["not_installed", "not_signed_in", "rate_limited", "timeout", "bad_output", "cancelled", "failed"]},
                "message": str_, "model": nullable, "outcome": any, "winner": any, "fixed": {"type": "boolean"}, "remaining_failures": {"type": "integer"}
            }
        }),
        SchemaName::Share => json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "title": "cadre share result (an upload, a --dry-run, or a --remove)",
            "type": "object",
            "required": ["schemaVersion", "run"],
            "properties": {
                "schemaVersion": {"const": store::SCHEMA_VERSION}, "run": str_,
                "url": nullable, "gist_url": nullable, "target": {"enum": ["gist", "command"]}, "dry_run": {"type": "boolean"},
                "files": strs, "warnings": strs, "pages": strs, "removed": str_
            }
        }),
        SchemaName::Bundle => bundle::schema(),
    }
}
