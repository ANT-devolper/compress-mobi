//! compress-mobi CLI entry point.

use clap::Parser;
use compress_mobi::{Cli, RunReport, run};

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(report) => {
            print_report(&report);
            if report.had_failures() {
                std::process::ExitCode::FAILURE
            } else {
                std::process::ExitCode::SUCCESS
            }
        }
        Err(err) => {
            eprintln!("error: {err:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Print one line per file plus a final total.
fn print_report(report: &RunReport) {
    for outcome in &report.outcomes {
        let name = outcome.path.display();
        match &outcome.result {
            Ok(stats) => println!(
                "ok:   {name} — {} -> {} bytes ({:.1}% smaller), {} image(s)",
                stats.input_bytes,
                stats.output_bytes,
                stats.reduction_percent(),
                stats.images_recompressed,
            ),
            Err(err) => eprintln!("fail: {name} — {err}"),
        }
    }

    let total_in = report.total_input_bytes();
    let total_out = report.total_output_bytes();
    let reduction = if total_in == 0 {
        0.0
    } else {
        (total_in - total_out) as f64 / total_in as f64 * 100.0
    };
    println!(
        "total: {} ok, {} failed — {} -> {} bytes ({:.1}% smaller), {} image(s)",
        report.succeeded(),
        report.failed(),
        total_in,
        total_out,
        reduction,
        report.total_images(),
    );
}
