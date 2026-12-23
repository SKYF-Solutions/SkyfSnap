//! Zero-dependency CLI argument controller translating raw argv into `LaunchCommand`.

use skyfsnap_domain::action::{AppAction, LaunchCommand};

pub fn parse_cli_args<I, S>(args: I) -> LaunchCommand
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut iter = args.into_iter();
    // Skip argv[0] (executable path)
    let _ = iter.next();

    for raw in iter {
        match raw.as_ref() {
            "--background" | "--tray" | "-b" => return LaunchCommand::StartBackground,
            "--capture" | "-c" => return LaunchCommand::RunOrTrigger(AppAction::CaptureRegion),
            "--last" | "-l" => return LaunchCommand::RunOrTrigger(AppAction::CaptureLastRegion),
            "--fullscreen" | "-f" => {
                return LaunchCommand::RunOrTrigger(AppAction::CaptureFullscreen)
            }
            "--window" | "-w" => {
                return LaunchCommand::RunOrTrigger(AppAction::CaptureActiveWindow)
            }
            "--record" | "-r" => return LaunchCommand::RunOrTrigger(AppAction::RecordRegion),
            "--scroll" | "-s" => return LaunchCommand::RunOrTrigger(AppAction::CaptureScrolling),
            "--pin" | "-p" => return LaunchCommand::RunOrTrigger(AppAction::PinClipboard),
            "--ocr" | "-o" => return LaunchCommand::RunOrTrigger(AppAction::OcrRegion),
            "--settings" => return LaunchCommand::RunOrTrigger(AppAction::OpenSettings),
            "--ping" => return LaunchCommand::RunOrTrigger(AppAction::Ping),
            "--quit" | "-q" => return LaunchCommand::RunOrTrigger(AppAction::Quit),
            "--register-alias" => return LaunchCommand::RegisterAlias,
            "--unregister-alias" => return LaunchCommand::UnregisterAlias,
            "--version" | "-v" | "-V" => return LaunchCommand::ShowVersion,
            "--help" | "-h" => return LaunchCommand::ShowHelp,
            _ => {}
        }
    }

    // Bare launch (`skyfSnap` or `ss`): trigger CaptureRegion immediately if running,
    // or start resident and trigger capture on first launch.
    LaunchCommand::RunOrTrigger(AppAction::CaptureRegion)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_primary_cli_flags() {
        assert_eq!(
            parse_cli_args(["ss"]),
            LaunchCommand::RunOrTrigger(AppAction::CaptureRegion)
        );
        assert_eq!(
            parse_cli_args(["skyfSnap", "--background"]),
            LaunchCommand::StartBackground
        );
        assert_eq!(
            parse_cli_args(["ss", "-r"]),
            LaunchCommand::RunOrTrigger(AppAction::RecordRegion)
        );
        assert_eq!(
            parse_cli_args(["ss", "--register-alias"]),
            LaunchCommand::RegisterAlias
        );
        assert_eq!(
            parse_cli_args(["ss", "--quit"]),
            LaunchCommand::RunOrTrigger(AppAction::Quit)
        );
        assert_eq!(
            parse_cli_args(["ss", "--version"]),
            LaunchCommand::ShowVersion
        );
    }
}
