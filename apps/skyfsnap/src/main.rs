//! Entry point for `skyfSnap` (quick alias: `ss`).
//! Contains zero business logic — parses CLI arguments and delegates to the Composition Root.

#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod di;

use std::process::ExitCode;

use skyfsnap_adapters::cli::parse_cli_args;
use skyfsnap_application::use_cases::bootstrap::BootstrapOutcome;
#[cfg(windows)]
use skyfsnap_domain::action::LaunchCommand;

fn main() -> ExitCode {
    #[cfg(windows)]
    skyfsnap_infra_win::enable_per_monitor_dpi_v2();

    let command = parse_cli_args(std::env::args());

    #[cfg(windows)]
    if matches!(
        command,
        LaunchCommand::ShowHelp
            | LaunchCommand::ShowVersion
            | LaunchCommand::RegisterAlias
            | LaunchCommand::UnregisterAlias
    ) {
        skyfsnap_infra_win::attach_parent_console_if_present();
    }

    match di::run(command) {
        Ok(BootstrapOutcome::CommandMessage(msg)) => {
            println!("{msg}");
            ExitCode::SUCCESS
        }
        Ok(BootstrapOutcome::ForwardedToExisting(_))
        | Ok(BootstrapOutcome::ExitedCleanly { .. }) => ExitCode::SUCCESS,
        Err(err) => {
            #[cfg(windows)]
            skyfsnap_infra_win::attach_parent_console_if_present();
            eprintln!("skyfSnap error: {err}");
            ExitCode::FAILURE
        }
    }
}
