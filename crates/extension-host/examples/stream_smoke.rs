use sodashitsu_extension_host::{
    lines::{LineItem, LineReader},
    logs::LogBuffer,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut reader = LineReader::new(8)?;
    let input = b"{}\r\n\xef\xbb\xbf{}\nlonger-than-eight\n{}\n";
    let mut items = vec![];
    for chunk in input.chunks(1) {
        reader.push(chunk);
        while let Some(item) = reader.next_item() {
            items.push(item);
        }
    }
    assert_eq!(
        items,
        vec![
            LineItem::Line {
                text: "{}".into(),
                bytes: 2
            },
            LineItem::Line {
                text: "\u{feff}{}".into(),
                bytes: 5
            },
            LineItem::TooLong { bytes: 9 },
            LineItem::Line {
                text: "{}".into(),
                bytes: 2
            }
        ]
    );
    let mut log = LogBuffer::default();
    for chunk in "\x1b log 日本語😀\ntail".as_bytes().chunks(3) {
        log.push(chunk)?;
    }
    log.push(&[0xe6, 0x93])?;
    log.finish();
    assert_eq!(log.snapshot().lines, vec!["? log 日本語😀", "tail�"]);
    assert_eq!(log.snapshot().dropped, 0);
    println!(
        "native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)"
    );
    Ok(())
}
