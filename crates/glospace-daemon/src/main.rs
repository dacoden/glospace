// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
mod policy;
mod runtime;

use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    version,
    about = "Observe keyboard profile/layer changes without applying settings"
)]
struct Args {
    /// Profile file to observe (never written by this service)
    #[arg(long)]
    config: Option<PathBuf>,
    /// Retired lighting replay flag. Refused before opening any device.
    #[arg(long)]
    apply_lighting: bool,
    /// Retired reconnect replay flag. Refused before opening any device.
    #[arg(long, requires = "apply_lighting")]
    apply_on_connect: bool,
    /// Perform a single observation pass and exit (always observation-only)
    #[arg(long)]
    once: bool,
    /// Exit after this many seconds (useful for resource measurements)
    #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
    run_for: Option<u64>,
    /// Print HID reports to stderr
    #[arg(long)]
    trace_hid: bool,
}

impl Args {
    fn observation_only(&self) -> Result<(), String> {
        if self.apply_lighting || self.apply_on_connect {
            return Err(
                "Automatic writes are disabled. Remove --apply-lighting and --apply-on-connect."
                    .into(),
            );
        }
        Ok(())
    }
}

fn main() -> Result<(), String> {
    let args = Args::parse();
    glospace_protocol::set_report_logging(args.trace_hid);
    runtime::run(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_writer_flags_are_refused_before_discovery() {
        let args = Args::try_parse_from(["glospace-daemon"]).unwrap();
        assert!(!args.apply_lighting);
        assert!(!args.apply_on_connect);
        for extra in [vec![], vec!["--apply-on-connect"], vec!["--once"]] {
            let args = Args::try_parse_from(
                ["glospace-daemon", "--apply-lighting"]
                    .into_iter()
                    .chain(extra),
            )
            .unwrap();
            assert!(args.observation_only().is_err());
        }
        assert!(Args::try_parse_from(["glospace-daemon", "--apply-on-connect"]).is_err());
        assert!(Args::try_parse_from(["glospace-daemon", "--run-for", "0"]).is_err());
    }
}

// Proposed switch policy has no production entry point or transport.
#[cfg(test)]
mod restoration;
