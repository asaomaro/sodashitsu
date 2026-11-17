use sodashitsu_terminal::{LiveConfig, LiveSession, QueryContext, ResponseRole};
pub fn terminal(cols: usize, rows: usize) -> LiveSession {
    LiveSession::new(
        LiveConfig {
            cols,
            rows,
            ..LiveConfig::default()
        },
        QueryContext::default(),
        ResponseRole::Owner,
    )
    .unwrap()
}
pub fn draw(terminal: &mut LiveSession, lines: &[(usize, &str)], cursor: (usize, usize)) {
    let mut text = String::from("\x1b[2J");
    for (row, line) in lines {
        text.push_str(&format!("\x1b[{};1H{line}", row + 1));
    }
    text.push_str(&format!("\x1b[{};{}H", cursor.1 + 1, cursor.0 + 1));
    feed(terminal, &text);
}
pub fn feed(terminal: &mut LiveSession, text: &str) {
    for chunk in text.as_bytes().chunks(8192) {
        terminal.feed(chunk).unwrap();
    }
}
