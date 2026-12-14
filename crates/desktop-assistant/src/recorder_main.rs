use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    sodashitsu_desktop_assistant::audio_recording::run_cli(&args)
}

#[cfg(test)]
mod tests {
    use sodashitsu_desktop_assistant::audio_recording::{CliCommand, parse_args};

    #[test]
    fn recorder_binary_parses_help_and_devices() {
        assert_eq!(parse_args(&["--help".into()]), Ok(CliCommand::Help));
        assert_eq!(parse_args(&["devices".into()]), Ok(CliCommand::Devices));
    }
}
