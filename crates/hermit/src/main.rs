mod cli;

use anyhow::{Context, Result, bail};
use clap::Parser;
use cli::{Cli, Commands};
use hermit_core::{
    HermitHome, Profiler, default_home, format_tree, pkg_info, store,
};

fn main() -> Result<()> {
    let cli = Cli::parse();
    let home = HermitHome::new(cli.home.unwrap_or_else(default_home));
    home.ensure_layout()
        .with_context(|| format!("create home {}", home.root.display()))?;

    let mut profiler = Profiler::new(cli.profile);

    match cli.command {
        Commands::Install { packages } => {
            let ids = store::install(&home, &packages, &mut profiler)?;
            for id in &ids {
                println!("installed {id}");
            }
        }
        Commands::Remove { packages } => {
            let removed = store::remove(&home, &packages)?;
            for r in removed {
                println!("removed {r}");
            }
        }
        Commands::Update { packages } => {
            let ids = store::update(&home, &packages, &mut profiler)?;
            for id in &ids {
                println!("updated {id}");
            }
        }
        Commands::Search { query } => {
            let index = home.load_index()?;
            let hits = index.search(&query);
            if hits.is_empty() {
                println!("no matches for `{query}`");
            } else {
                for p in hits {
                    println!(
                        "{}@{}  {}",
                        p.name,
                        p.version,
                        if p.description.is_empty() {
                            ""
                        } else {
                            p.description.as_str()
                        }
                    );
                }
            }
        }
        Commands::Info { package } => {
            print!("{}", pkg_info(&home, &package)?);
        }
        Commands::Tree { package } => {
            let db = home.load_db()?;
            match format_tree(&db, &package) {
                Some(t) => print!("{t}"),
                None => bail!("package `{package}` is not installed"),
            }
        }
    }

    if let Some(report) = profiler.finish() {
        eprint!("{}", report.render());
    }

    Ok(())
}
