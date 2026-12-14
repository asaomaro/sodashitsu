use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    sodashitsu_desktop_assistant::windows_assistant::run_cli(&args)
}

#[cfg(test)]
mod tests {
    use sodashitsu_desktop_assistant::windows_assistant::{CliCommand, parse_args};

    #[test]
    fn windows_assistant_binary_parses_help() {
        assert_eq!(parse_args(&["--help".into()]), Ok(CliCommand::Help));
    }
}
