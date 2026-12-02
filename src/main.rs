// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about = "Evidence-oriented schema tooling (bootstrap)")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Report bootstrap progress, not accepted API facts.
    Status,
}

fn main() {
    use clap::CommandFactory;
    match Cli::parse().command {
        Some(Command::Status) => println!(
            "stage=bootstrap\np0=pending\naccepted_contract=none\nsource_snapshots=none\nlive_observations=none\nrust_refinement=not_implemented"
        ),
        None => {
            Cli::command().print_help().expect("write help");
            println!();
        }
    }
}
