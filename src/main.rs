use anyhow::{Context, Result, ensure};
use cdf::{
    Store, add, config_path, edit, index, move_item, reorder, selected_path, validated_favorite,
};
use clap::{Parser, Subcommand, ValueEnum};
use std::{io::Write, path::PathBuf};

#[derive(Parser)]
#[command(
    version,
    about = "Change directory favorites",
    after_help = "Indices are 1-based. Run `cdf init <shell>` for shell integration."
)]
struct Cli {
    /// Favorites file (also accepts CDF_CONFIG)
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    /// Open the terminal favorites manager
    #[arg(long, conflicts_with = "index")]
    manage: bool,
    /// Navigate directly to a favorite by its 1-based index
    index: Option<usize>,
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Show favorites with their 1-based indices
    List {
        #[arg(long)]
        json: bool,
    },
    /// Add a directory, optionally inserting at an index
    Add {
        name: String,
        path: String,
        #[arg(long)]
        index: Option<usize>,
    },
    /// Edit a favorite's name and/or directory
    Edit {
        index: usize,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        path: Option<String>,
    },
    /// Remove one favorite
    Remove { index: usize },
    /// Move a favorite to a final 1-based position
    Move { from: usize, to: usize },
    /// Set the complete order, e.g. `cdf reorder 3 1 2`
    Reorder { indices: Vec<usize> },
    /// Print a favorite's path (or navigate with shell integration)
    Path { index: usize },
    /// Open the terminal favorites manager
    Manage,
    /// Print shell integration; evaluate it from your shell profile
    Init { shell: Shell },
    /// Print the resolved favorites file location
    Config,
}

#[derive(Clone, Copy, ValueEnum)]
enum Shell {
    Bash,
    Zsh,
    Fish,
    Powershell,
}

fn navigate(path: &str) -> Result<()> {
    if let Some(file) = std::env::var_os("CDF_SHELL_FILE") {
        std::fs::write(file, path).context("Cannot write shell navigation result")?;
    } else {
        std::io::stdout().write_all(path.as_bytes())?;
    }
    Ok(())
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    ensure!(
        !(cli.command.is_some() && (cli.manage || cli.index.is_some())),
        "Do not combine a subcommand with --manage or a positional index"
    );
    if let Some(Commands::Init { shell }) = cli.command {
        print!(
            "{}",
            cdf::shell::init(match shell {
                Shell::Bash => "bash",
                Shell::Zsh => "zsh",
                Shell::Fish => "fish",
                Shell::Powershell => "powershell",
            })?
        );
        return Ok(());
    }
    let store = Store {
        path: cli.config.map(Ok).unwrap_or_else(config_path)?,
    };
    match cli.command {
        Some(Commands::Config) => println!("{}", store.path.display()),
        Some(Commands::List { json }) => {
            let items = store.load()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else {
                for (i, f) in items.iter().enumerate() {
                    println!(
                        "{}\t{}\t{}",
                        i + 1,
                        cdf::visible(&f.name),
                        cdf::visible(&f.path)
                    );
                }
            }
        }
        Some(Commands::Add { name, path, index }) => {
            let favorite = validated_favorite(&name, &path)?;
            store.update(|items| add(items, favorite, index))?;
        }
        Some(Commands::Edit {
            index: at,
            name,
            path,
        }) => {
            ensure!(
                name.is_some() || path.is_some(),
                "Specify --name and/or --path"
            );
            store.update(|items| {
                let old = &items[index(at, items.len())?];
                // Renaming remains possible when a saved directory is offline.
                let item = if let Some(path) = path {
                    validated_favorite(name.as_deref().unwrap_or(&old.name), &path)?
                } else {
                    let name = name.unwrap();
                    cdf::Favorite {
                        name: cdf::validated_name(&name)?.into(),
                        path: old.path.clone(),
                    }
                };
                edit(items, at, item)
            })?;
        }
        Some(Commands::Remove { index: at }) => store.update(|items| {
            items.remove(index(at, items.len())?);
            Ok(())
        })?,
        Some(Commands::Move { from, to }) => store.update(|items| move_item(items, from, to))?,
        Some(Commands::Reorder { indices }) => store.update(|items| reorder(items, &indices))?,
        Some(Commands::Path { index }) => navigate(selected_path(&store.load()?, index)?)?,
        Some(Commands::Manage) => cdf::ui::manage(&store)?,
        None if cli.manage => cdf::ui::manage(&store)?,
        None => {
            let items = store.load()?;
            let chosen = match cli.index {
                Some(i) => i,
                None => match cdf::ui::pick(&items)? {
                    Some(i) => i,
                    None => std::process::exit(130),
                },
            };
            navigate(selected_path(&items, chosen)?)?;
        }
        Some(Commands::Init { .. }) => unreachable!(),
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("cdf: {error:#}");
        std::process::exit(1);
    }
}
