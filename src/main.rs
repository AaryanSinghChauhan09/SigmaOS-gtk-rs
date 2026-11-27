#![forbid(unsafe_code)]
use clap::{Parser, Subcommand};
#[derive(Parser)]
#[command(name = "sigmaos-gtk-rs", about = "Rust GTK4 bindings and widget integration for SigmaOS")]
struct Cli { #[command(subcommand)] cmd: Commands }
#[derive(Subcommand)]
enum Commands { List, Status }
fn main() {
    let cli = Cli::parse();
    match cli.cmd {
        Commands::List   => println!("sigmaos-gtk-rs: no entries configured."),
        Commands::Status => println!("sigmaos-gtk-rs: ready."),
    }
}
