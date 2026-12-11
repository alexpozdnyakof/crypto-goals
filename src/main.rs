mod check;
mod config;
mod derive;
mod ton;

use check::Checker;
use clap::{Parser, Subcommand};
use config::{GoalsFile, GoalsSpec};
use derive::derive_goals;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "crypto-goals", version, about = "HD donation address derivation and milestone tracker")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Derive public donation addresses from a BIP-39 seed phrase (hidden prompt)
    Derive {
        /// Goal definitions TOML
        #[arg(short, long)]
        config: PathBuf,
        /// Output JSON with public addresses only
        #[arg(short, long, default_value = "donate-goals.json")]
        out: PathBuf,
        /// Verify BTC index 0 against the receive address shown in Trust Wallet
        #[arg(long)]
        verify_btc: Option<String>,
        /// Verify EVM index 0 against the receive address shown in Trust Wallet
        #[arg(long)]
        verify_evm: Option<String>,
        /// Verify TRON index 0 against the receive address shown in Trust Wallet
        #[arg(long)]
        verify_tron: Option<String>,
        /// Verify Solana index 0 against the receive address shown in Trust Wallet
        #[arg(long)]
        verify_sol: Option<String>,
        /// Verify TON index 0 against the receive address shown in Trust Wallet
        #[arg(long)]
        verify_ton: Option<String>,
    },
    /// Query public blockchain APIs and write current funding progress
    Check {
        /// Public addresses JSON produced by `derive`
        #[arg(short, long)]
        config: PathBuf,
        /// Output progress JSON consumed by donate.html
        #[arg(short, long, default_value = "donate-data.json")]
        out: PathBuf,
        #[arg(long, default_value = "https://ethereum-rpc.publicnode.com")]
        evm_rpc: String,
        #[arg(long, default_value = "https://api.mainnet-beta.solana.com")]
        sol_rpc: String,
    },
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    match Cli::parse().command {
        Command::Derive { config, out, verify_btc, verify_evm, verify_tron, verify_sol, verify_ton } => {
            let raw = std::fs::read_to_string(&config).map_err(|e| format!("{}: {e}", config.display()))?;
            let spec: GoalsSpec = toml::from_str(&raw).map_err(|e| format!("bad TOML: {e}"))?;
            if spec.goals.is_empty() {
                return Err("no [[goals]] defined in config".into());
            }

            let verify = derive::VerifyAddrs {
                btc: or_prompt(verify_btc, "BTC")?,
                evm: or_prompt(verify_evm, "EVM")?,
                tron: or_prompt(verify_tron, "TRON")?,
                solana: or_prompt(verify_sol, "Solana")?,
                ton: or_prompt(verify_ton, "TON")?,
            };

            let phrase = if io::stdin().is_terminal() {
                rpassword::prompt_password("Enter 12-word seed phrase (input hidden, never stored): ")
                    .map_err(|e| e.to_string())?
            } else {
                let mut line = String::new();
                io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
                line
            };
            let result = derive_goals(&spec, &phrase, &verify)?;
            drop(phrase);

            let json = serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?;
            std::fs::write(&out, format!("{json}\n")).map_err(|e| format!("{}: {e}", out.display()))?;
            println!("wrote {} goal(s) with public addresses to {}", result.goals.len(), out.display());
            for g in &result.goals {
                println!("  [{}] {}", g.id, g.name);
            }
        }
        Command::Check { config, out, evm_rpc, sol_rpc } => {
            let raw = std::fs::read_to_string(&config).map_err(|e| format!("{}: {e}", config.display()))?;
            let file: GoalsFile = serde_json::from_str(&raw).map_err(|e| format!("bad JSON: {e}"))?;
            let checker = Checker::new(evm_rpc, sol_rpc)?;
            let data = checker.check_file(&file)?;
            let json = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
            std::fs::write(&out, format!("{json}\n")).map_err(|e| format!("{}: {e}", out.display()))?;
            println!("updated {}", out.display());
            for g in &data.goals {
                println!("  [{}] ${:.2} / ${:.2}", g.id, g.raised_usd, g.target_usd);
            }
        }
    }
    Ok(())
}

fn or_prompt(value: Option<String>, chain: &str) -> Result<Option<String>, String> {
    match value {
        Some(v) => Ok(Some(v)),
        None if io::stdin().is_terminal() => {
            prompt_optional(&format!("{chain} receive address from Trust Wallet (optional): "))
        }
        None => Ok(None),
    }
}

fn prompt_optional(prompt: &str) -> Result<Option<String>, String> {
    print!("{prompt}");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
    let trimmed = line.trim();
    Ok(if trimmed.is_empty() { None } else { Some(trimmed.to_string()) })
}
