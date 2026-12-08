mod common;
mod feature;

use anyhow::Result;

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("daemon") => feature::daemon::run(&args[1..]),
        _ => feature::cli::run(&args),
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("magicbookartd: {error:#}");
        std::process::exit(1);
    }
}
