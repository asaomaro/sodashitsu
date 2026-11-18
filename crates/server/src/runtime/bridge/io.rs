//! One bounded frame at a time; retain the bootstrap decoder/encoder for sequence continuity.
use super::super::{Error, Result};
use sodashitsu_machines::{
    limits,
    wire::{Decoder, Encoder, Frame, Kind},
};
use std::{
    io,
    pin::Pin,
    task::{Context, Poll},
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};
use uuid::Uuid;
pub(in crate::runtime) trait Io: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Io for T {}
pub(in crate::runtime) type BoxIo = Box<dyn Io>;
/// Reads exactly one frame, leaving the following frame in the actual transport.
/// Header validation precedes the bounded payload allocation.
pub(in crate::runtime) async fn read<R: AsyncRead + Unpin>(
    reader: &mut R,
    decoder: &mut Decoder,
) -> Result<Option<Frame>> {
    let mut header = [0; limits::HEADER_BYTES];
    let n = reader
        .read(&mut header)
        .await
        .map_err(|_| Error::Unavailable)?;
    if n == 0 {
        decoder.eof().map_err(|_| Error::InvalidInput)?;
        return Ok(None);
    }
    reader
        .read_exact(&mut header[n..])
        .await
        .map_err(|_| Error::InvalidInput)?;
    let (used, frame) = decoder.push(&header).map_err(|_| Error::InvalidInput)?;
    if used != header.len() {
        return Err(Error::InvalidInput);
    }
    if frame.is_some() {
        return Ok(frame);
    }
    let len = u32::from_be_bytes(header[8..12].try_into().expect("fixed header")) as usize;
    if len > limits::DATA_BYTES {
        return Err(Error::InvalidInput);
    }
    let mut payload = vec![0; len];
    reader
        .read_exact(&mut payload)
        .await
        .map_err(|_| Error::InvalidInput)?;
    let (used, frame) = decoder.push(&payload).map_err(|_| Error::InvalidInput)?;
    if used != len || frame.is_none() {
        return Err(Error::InvalidInput);
    }
    Ok(frame)
}
pub(in crate::runtime) async fn write<W: AsyncWrite + Unpin>(
    writer: &mut W,
    encoder: &mut Encoder,
    kind: Kind,
    id: Uuid,
    payload: &[u8],
) -> Result<()> {
    write_with(encoder, kind, id, payload, |cx, bytes| {
        Pin::new(&mut *writer).poll_write(cx, bytes)
    })
    .await
}

pub(super) async fn write_with(
    encoder: &mut Encoder,
    kind: Kind,
    id: Uuid,
    payload: &[u8],
    mut poll_write: impl FnMut(&mut Context<'_>, &[u8]) -> Poll<io::Result<usize>>,
) -> Result<()> {
    let bytes = encoder
        .encode(kind, id, payload)
        .map_err(|_| Error::InvalidInput)?;
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        let mut remaining = bytes.as_slice();
        while !remaining.is_empty() {
            let written = std::future::poll_fn(|cx| poll_write(cx, remaining))
                .await
                .map_err(|_| Error::Unavailable)?;
            if written == 0 {
                return Err(Error::Unavailable);
            }
            remaining = remaining.get(written..).ok_or(Error::Internal)?;
        }
        Ok(())
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_machines::{RemoteDirectory, control::Control};
    use tokio::io::AsyncWriteExt;
    use tokio::net::UnixStream;
    fn id(n: u128) -> Uuid {
        Uuid::from_u128(0xc0000000000040008000000000000000 | n)
    }
    #[tokio::test]
    async fn actual_unix_fragmentation_coalescence_and_bootstrap_sequence_continuity() {
        let (mut sender, mut receiver) = UnixStream::pair().unwrap();
        let mut encoder = Encoder::new();
        let connect = Control::Connect {
            state_dir: RemoteDirectory::parse("/srv/制作 作業").unwrap(),
        };
        let first = encoder.encode_control(id(1), &connect).unwrap();
        let data: Vec<u8> = (0..16384).map(|n| (n % 256) as u8).collect();
        let second = encoder.encode(Kind::Data, id(2), &data).unwrap();
        let all = [first.clone(), second].concat();
        let task = tokio::spawn(async move {
            for chunk in all.chunks(7) {
                sender.write_all(chunk).await.unwrap();
            }
            sender.shutdown().await.unwrap();
        });
        let mut decoder = Decoder::new();
        let frame = read(&mut receiver, &mut decoder).await.unwrap().unwrap();
        assert_eq!(frame.sequence(), 1);
        assert_eq!(frame.kind(), Kind::Connect);
        assert_eq!(frame.payload(), connect.encode().unwrap());
        let frame = read(&mut receiver, &mut decoder).await.unwrap().unwrap();
        assert_eq!(frame.sequence(), 2);
        assert_eq!(frame.payload(), data);
        assert!(read(&mut receiver, &mut decoder).await.unwrap().is_none());
        task.await.unwrap();
    }
    #[tokio::test]
    async fn malformed_header_and_truncated_payload_end_only_owned_transport() {
        for bytes in [b"BAD!".to_vec(), {
            let mut e = Encoder::new();
            let mut bytes = e.encode(Kind::Data, id(2), b"partial").unwrap();
            bytes.pop();
            bytes
        }] {
            let (mut sender, mut receiver) = UnixStream::pair().unwrap();
            let task = tokio::spawn(async move {
                sender.write_all(&bytes).await.unwrap();
                sender.shutdown().await.unwrap();
            });
            assert!(read(&mut receiver, &mut Decoder::new()).await.is_err());
            task.await.unwrap();
        }
    }
}
