//! Codec-only process fixture. Does not open SSH, authenticate, or grant machine access.
use sodashitsu_machines::wire::{Decoder, Encoder};
use std::io::{Read, Write};
fn run() -> Result<(), ()> {
    let mut decoder = Decoder::new();
    let mut encoder = Encoder::new();
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    let mut buffer = [0; 8192];
    let mut frames = 0usize;
    loop {
        let n = input.read(&mut buffer).map_err(|_| ())?;
        if n == 0 {
            decoder.eof().map_err(|_| ())?;
            break;
        }
        let mut offset = 0;
        while offset < n {
            let (used, frame) = decoder.push(&buffer[offset..n]).map_err(|_| ())?;
            if used == 0 {
                return Err(());
            }
            offset += used;
            if let Some(frame) = frame {
                frames += 1;
                if frames > 64 {
                    return Err(());
                }
                let bytes = encoder
                    .encode(frame.kind(), frame.channel_id(), frame.payload())
                    .map_err(|_| ())?;
                output.write_all(&bytes).map_err(|_| ())?;
            }
        }
    }
    if frames == 0 {
        return Err(());
    }
    output.flush().map_err(|_| ())?;
    Ok(())
}
fn main() {
    if run().is_err() {
        eprintln!("machine codec rejected");
        std::process::exit(1);
    }
}
