//! Fixed OpenSSH execution. No profile-supplied command, program, or arguments.
use super::super::{
    Error, Result,
    bridge::{io, mux},
};
use sodashitsu_machines::{
    Profile,
    control::Control,
    wire::{Decoder, Encoder},
};
use std::{
    pin::Pin,
    process::Command,
    task::{Context, Poll},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    process::{ChildStdin, ChildStdout},
    sync::watch,
};
use uuid::Uuid;
mod process;
#[cfg(test)]
pub(super) use process::RegistrationFault;
pub(super) use process::Reservation;
pub(super) type Pool = process::Pool;
pub(super) type ProcessOwner = process::Owner;

fn command(profile: &Profile) -> Command {
    let mut command = Command::new("ssh");
    command.args([
        "-T",
        "-a",
        "-x",
        "-e",
        "none",
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=10",
        "-o",
        "ConnectionAttempts=1",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "UpdateHostKeys=no",
        "-o",
        "CheckHostIP=no",
        "-o",
        "ClearAllForwardings=yes",
        "-o",
        "PermitLocalCommand=no",
        "-o",
        "ControlMaster=no",
        "-o",
        "ControlPath=none",
        "-o",
        "ControlPersist=no",
        "-o",
        "ForkAfterAuthentication=no",
        "-o",
        "StdinNull=no",
        "-o",
        "SessionType=default",
        "-o",
        "RemoteCommand=none",
        "-o",
        "RequestTTY=no",
        "--",
        profile.target().as_str(),
        "soda",
        "bridge",
    ]);
    command
}
struct Pipes {
    input: ChildStdout,
    output: ChildStdin,
}
impl AsyncRead for Pipes {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.input).poll_read(cx, buf)
    }
}
impl AsyncWrite for Pipes {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.output).poll_write(cx, bytes)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.output).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.output).poll_shutdown(cx)
    }
}
/// The host retains this object if a handshake waiter is cancelled. A partial
/// handshake can only be closed; it is never replayed on this or another child.
pub(in crate::runtime) struct Attempt {
    pipes: Option<Pipes>,
    process: Option<process::Owner>,
    decoder: Decoder,
    encoder: Encoder,
    nonce: Uuid,
    directory: sodashitsu_machines::RemoteDirectory,
    started: bool,
    peer: Option<Uuid>,
    capabilities: Vec<String>,
}
pub(in crate::runtime) struct Connected {
    pub peer: Uuid,
    pub nonce: Uuid,
    pub capabilities: Vec<String>,
    pub io: io::BoxIo,
    pub decoder: Decoder,
    pub encoder: Encoder,
    pub process: ProcessOwner,
}
pub(in crate::runtime) struct Transport {
    pub peer: Uuid,
    pub capabilities: Vec<String>,
    pub nonce: Uuid,
    pub handle: mux::Handle,
    pub owner: mux::Owner,
    pub incoming: tokio::sync::mpsc::Receiver<mux::Incoming>,
    pub process: ProcessOwner,
}
impl Connected {
    pub async fn start_mux(mut self) -> Result<Transport> {
        let (handle, owner, incoming) =
            match mux::start(self.io, self.nonce, self.decoder, self.encoder) {
                Ok(mux) => mux,
                Err(error) => {
                    self.process.stop();
                    return if self.process.wait().await.complete {
                        Err(error)
                    } else {
                        Err(Error::ShutdownIncomplete)
                    };
                }
            };
        Ok(Transport {
            peer: self.peer,
            capabilities: self.capabilities,
            nonce: self.nonce,
            handle,
            owner,
            incoming,
            process: self.process,
        })
    }
}
impl Attempt {
    pub fn start(profile: &Profile, reservation: Reservation) -> Result<Self> {
        Self::spawn(profile, command(profile), reservation)
    }
    #[cfg(test)]
    pub(super) fn spawn_fixture(
        profile: &Profile,
        command: Command,
        reservation: Reservation,
    ) -> Result<Self> {
        Self::spawn(profile, command, reservation)
    }
    fn spawn(profile: &Profile, command: Command, reservation: Reservation) -> Result<Self> {
        let nonce = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
        let (input, output, owner) = process::spawn(command, reservation)?;
        Ok(Self {
            pipes: Some(Pipes { input, output }),
            process: Some(owner),
            decoder: Decoder::new(),
            encoder: Encoder::new(),
            nonce,
            directory: profile.remote_state_dir().clone(),
            started: false,
            peer: None,
            capabilities: Vec::new(),
        })
    }
    pub async fn handshake(&mut self, mut cancelled: watch::Receiver<bool>) -> Result<Uuid> {
        if self.started {
            return Err(Error::Conflict);
        }
        self.started = true;
        let result = {
            let owner = self.process.as_ref().ok_or(Error::Closed)?;
            let mut exited = owner.closed();
            let pipes = self.pipes.as_mut().ok_or(Error::Closed)?;
            let bootstrap = async {
                let connect = Control::Connect {
                    state_dir: self.directory.clone(),
                };
                io::write(
                    pipes,
                    &mut self.encoder,
                    connect.kind(),
                    self.nonce,
                    &connect.encode().map_err(|_| Error::Internal)?,
                )
                .await?;
                let hello = io::read(pipes, &mut self.decoder)
                    .await?
                    .ok_or(Error::Unavailable)?;
                if hello.channel_id() != self.nonce {
                    return Err(Error::Unauthorized);
                }
                match hello.control().map_err(|_| Error::InvalidInput)? {
                    Control::Hello {
                        server_instance_id,
                        capabilities,
                    } => Ok((server_instance_id, capabilities)),
                    _ => Err(Error::InvalidInput),
                }
            };
            if *cancelled.borrow() || *exited.borrow() {
                Err(Error::Closed)
            } else {
                tokio::select! { biased;
                    _ = cancelled.changed() => Err(Error::Closed),
                    _ = exited.changed() => Err(Error::Unavailable),
                    result = tokio::time::timeout(Duration::from_secs(15), bootstrap) => result.map_err(|_| Error::Unavailable).and_then(|r|r),
                }
            }
        };
        match result {
            Ok((peer, capabilities)) => {
                self.peer = Some(peer);
                self.capabilities = capabilities;
                self.process.as_ref().unwrap().handshake_finished();
                Ok(peer)
            }
            Err(error) => {
                self.close().await;
                Err(error)
            }
        }
    }
    #[cfg(test)]
    pub fn into_connected(mut self) -> Result<Connected> {
        self.take_connected()
    }
    pub fn take_connected(&mut self) -> Result<Connected> {
        let peer = self.peer.ok_or(Error::Unavailable)?;
        if self.process.as_ref().is_none_or(|p| *p.closed().borrow()) {
            return Err(Error::Unavailable);
        }
        Ok(Connected {
            peer,
            nonce: self.nonce,
            capabilities: std::mem::take(&mut self.capabilities),
            io: Box::new(self.pipes.take().ok_or(Error::Closed)?),
            decoder: std::mem::replace(&mut self.decoder, Decoder::new()),
            encoder: std::mem::replace(&mut self.encoder, Encoder::new()),
            process: self.process.take().ok_or(Error::Closed)?,
        })
    }
    pub async fn close(&mut self) -> bool {
        drop(self.pipes.take());
        if let Some(owner) = self.process.as_mut() {
            owner.stop();
            return owner.wait().await.complete;
        }
        false
    }
}

#[cfg(test)]
pub(super) mod tests;
