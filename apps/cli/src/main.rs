use clap::Parser;

#[derive(Parser)]
#[command(name = "omoide", version)]
struct Cli {}

fn main() {
    let _ = Cli::parse();
    println!("omoide {}", omoide_core::VERSION);
}
