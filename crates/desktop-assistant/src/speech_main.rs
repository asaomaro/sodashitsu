use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    sodashitsu_desktop_assistant::os_speech::run_cli(&args)
}

#[cfg(test)]
mod tests {
    use sodashitsu_desktop_assistant::os_speech::{CliCommand, parse_args};

    #[test]
    fn speech_binary_parses_help_and_voices() {
        assert_eq!(parse_args(&["--help".into()]), Ok(CliCommand::Help));
        assert_eq!(parse_args(&["voices".into()]), Ok(CliCommand::Voices));
    }
}
