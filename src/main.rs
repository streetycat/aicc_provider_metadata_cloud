mod config;
mod ndn_server;
mod publisher;
mod schema;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use config::AppConfig;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "provider-metadata-cloud")]
#[command(about = "Publish and serve BuckyOS AICC provider-driver metadata")]
struct Cli {
    #[arg(long, global = true, default_value = "config.json")]
    config: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Init {
        #[arg(long)]
        host: String,
        #[arg(long, default_value = "/var/lib/provider-metadata-cloud")]
        data_dir: PathBuf,
        #[arg(long)]
        signing_key_path: PathBuf,
        #[arg(long)]
        signing_kid: String,
        #[arg(long, default_value_t = 3200)]
        listen_port: u16,
        #[arg(long)]
        force: bool,
    },
    Validate,
    Publish {
        #[arg(long)]
        allow_delete: bool,
        #[arg(long)]
        dry_run: bool,
    },
    Status,
    Serve,
}

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let cli = Cli::parse();
    match cli.command {
        Command::Init {
            host,
            data_dir,
            signing_key_path,
            signing_kid,
            listen_port,
            force,
        } => {
            if cli.config.exists() && !force {
                bail!(
                    "configuration {} already exists; pass --force to replace it",
                    cli.config.display()
                );
            }
            let config = AppConfig::for_installation(
                &cli.config,
                data_dir,
                host,
                signing_key_path,
                signing_kid,
                listen_port,
            )?;
            config.create_layout()?;
            config.write(&cli.config)?;
            config.write_store_layout()?;
            println!("initialized {}", cli.config.display());
            println!("inbox: {}", config.inbox_dir.display());
            println!("public URL: {}", config.source_url());
        }
        Command::Validate => {
            let config = load_config(&cli.config)?;
            let documents = publisher::load_inbox(&config)?;
            println!("valid provider metadata documents: {}", documents.len());
            for driver in documents.keys() {
                println!("  {driver}");
            }
        }
        Command::Publish {
            allow_delete,
            dry_run,
        } => {
            let config = load_config(&cli.config)?;
            let result = publisher::publish(&config, allow_delete, dry_run).await?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        Command::Status => {
            let config = load_config(&cli.config)?;
            let status = publisher::status(&config)?;
            println!("{}", serde_json::to_string_pretty(&status)?);
        }
        Command::Serve => {
            let config = load_config(&cli.config)?;
            config.validate_runtime()?;
            ndn_server::serve(&config).await?;
        }
    }
    Ok(())
}

fn load_config(path: &PathBuf) -> Result<AppConfig> {
    AppConfig::load(path).with_context(|| format!("load configuration {}", path.display()))
}
