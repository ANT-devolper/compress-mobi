//! compress-mobi CLI entry point.

use clap::Parser;
use compress_mobi::{Cli, run};

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(stats) => {
            println!(
                "Compressed {} image(s): {} -> {} bytes ({:.1}% smaller)",
                stats.images_recompressed,
                stats.input_bytes,
                stats.output_bytes,
                stats.reduction_percent(),
            );
            std::process::ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err:#}");
            std::process::ExitCode::FAILURE
        }
    }
}
