use nix::{poll::{PollFd, PollFlags, PollTimeout, poll}, unistd::read};
use std::{io, os::fd::AsFd, time::{Duration, Instant}};
fn main() {
    let input = io::stdin();
    let end = Instant::now() + Duration::from_millis(100);
    let mut total = 0;
    loop {
        let remaining = end.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            println!("deadline");
            break;
        }
        let mut poll_fd = [PollFd::new(input.as_fd(), PollFlags::POLLIN)];
        let timeout = PollTimeout::try_from(remaining).unwrap();
        if poll(&mut poll_fd, timeout).unwrap() == 0 { continue; }
        let mut bytes = [0u8; 16];
        let count = read(input.as_fd(), &mut bytes).unwrap();
        if count == 0 {
            println!("eof with {total} bytes");
            break;
        }
        total += count;
    }
}
