mod bend;
mod check;
mod hook;
mod mcp;
mod session;
mod snapshot;
mod spec;
mod tags;
mod update;

use anyhow::{Context, Result, bail};
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

const VERSION: &str = match option_env!("SPECOS_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

const HELP: &str = "SpecOS: specs for coding agents

Usage:
  specos new <name>                 Create specs/<name>.md to fill in
  specos list [--json]              The specs and how many requirements each has
  specos show <spec> [--json]       A spec's requirements and the tests linked to each
  specos check [<spec>...] [--json] Run the linked tests; exit 0 when every requirement passes
  specos hook                       Claude Code hooks (SessionStart, Stop), JSON on stdin
  specos mcp                        MCP server on stdio: spec_read, spec_status
  specos update [--check]           Install the latest release when it is newer

A spec is a markdown file under specs/ with numbered requirements:
  - R1: A wrong password returns 401.
Diagrams and the API in a spec are requirements too, marked with an id:
  ```mermaid  %% S1 above a state transition, %% F1: name for a sequence flow,
              %% I1 above a C4 Rel(...) to another system
  ```openapi  # A1 after an operation or a response (YAML)
A test proves a requirement when a comment such as `spec: login.R1` names it,
on the test's line or right above it.
Tests run through `codeos test <file>:<line>` (CodeOS).

Options:
  -h, --help     Show this help
  -V, --version  Show the version";

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("specos: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
    let rest: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--json")
        .collect();
    match rest.as_slice() {
        [] | ["-h" | "--help" | "help"] => println!("{HELP}"),
        ["-V" | "--version"] => println!("specos {VERSION}"),
        ["update", opts @ ..] => {
            let opts: Vec<String> = opts.iter().map(|s| s.to_string()).collect();
            return Ok(ExitCode::from(update::cli(&opts, VERSION) as u8));
        }
        ["hook"] => {
            let mut input = String::new();
            std::io::stdin().read_to_string(&mut input)?;
            if let Some(out) = hook::handle(&input, &check::Codeos, &hook::state_dir()) {
                println!("{out}");
            }
        }
        ["mcp"] => mcp::serve(&check::Codeos)?,
        ["new", name] => new_spec(name)?,
        ["list"] => {
            let specs = spec::load_all(&root()?)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&specs)?);
            } else {
                println!("{}", mcp::list(&specs));
            }
        }
        ["show", name] => {
            let root = root()?;
            let specs = spec::load_all(&root)?;
            let spec = mcp::find(&specs, &spec::normalize_id(name))?;
            let all_tags = tags::scan(&root);
            if json {
                let linked: Vec<_> = all_tags.iter().filter(|t| t.spec == spec.id).collect();
                let out = serde_json::json!({"spec": spec, "tests": linked});
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!("{}", mcp::describe(&root, spec, &all_tags));
            }
        }
        ["check", names @ ..] => {
            let root = root()?;
            let specs = spec::load_all(&root)?;
            let chosen = if names.is_empty() {
                specs.clone()
            } else {
                names
                    .iter()
                    .map(|n| mcp::find(&specs, &spec::normalize_id(n)).cloned())
                    .collect::<Result<Vec<_>>>()?
            };
            if chosen.is_empty() {
                println!("{}", mcp::list(&specs));
                return Ok(ExitCode::SUCCESS);
            }
            let all_tags = tags::scan(&root);
            let report = check::check(&root, &chosen, &specs, &all_tags, &check::Codeos);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("{}", check::render(&report));
            }
            if !report.ok {
                return Ok(ExitCode::from(1));
            }
        }
        _ => bail!("unknown command: {} (see specos --help)", rest.join(" ")),
    }
    Ok(ExitCode::SUCCESS)
}

fn root() -> Result<PathBuf> {
    let cwd = std::env::current_dir()?;
    spec::find_root(&cwd).with_context(|| {
        format!(
            "no specs/ folder at or above {}; create one with `specos new <name>`",
            cwd.display()
        )
    })
}

fn new_spec(name: &str) -> Result<()> {
    let id = spec::normalize_id(name);
    let root = spec::find_root(&std::env::current_dir()?).unwrap_or(std::env::current_dir()?);
    let path = root.join(spec::SPECS_DIR).join(format!("{id}.md"));
    if path.exists() {
        bail!("{} already exists", path.display());
    }
    std::fs::create_dir_all(path.parent().expect("has a parent"))?;
    let title = id.rsplit('/').next().unwrap_or(&id);
    let mut title_case = title.replace(['-', '_'], " ");
    if let Some(first) = title_case.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    std::fs::write(
        &path,
        format!(
            "# {title_case}\n\n\
             What this feature is for, in a sentence or two.\n\n\
             ## Requirements\n\n\
             - R1: \n\
             - R2: \n"
        ),
    )?;
    println!("{}", path.display());
    Ok(())
}
