use crate::{
    Error, Result,
    control::{self, Control},
    limits,
};
use uuid::Uuid;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Connect = 1,
    Attach,
    Hello,
    RealmOpen,
    RealmReady,
    RealmResume,
    RealmClose,
    RealmClosed,
    Open,
    Opened,
    Data,
    Window,
    HalfClose,
    Close,
    Closed,
    Ping,
    Pong,
    Error,
    Goaway,
}
impl Kind {
    fn parse(value: u8) -> Result<Self> {
        Ok(match value {
            1 => Self::Connect,
            2 => Self::Attach,
            3 => Self::Hello,
            4 => Self::RealmOpen,
            5 => Self::RealmReady,
            6 => Self::RealmResume,
            7 => Self::RealmClose,
            8 => Self::RealmClosed,
            9 => Self::Open,
            10 => Self::Opened,
            11 => Self::Data,
            12 => Self::Window,
            13 => Self::HalfClose,
            14 => Self::Close,
            15 => Self::Closed,
            16 => Self::Ping,
            17 => Self::Pong,
            18 => Self::Error,
            19 => Self::Goaway,
            _ => return Err(Error::Invalid),
        })
    }
    pub fn max_payload(self) -> usize {
        match self {
            Self::Connect => limits::REQUEST_BYTES,
            Self::Data => limits::DATA_BYTES,
            Self::Window => 8,
            Self::HalfClose | Self::Closed => 0,
            _ => limits::CONTROL_BYTES,
        }
    }
    fn valid_length(self, n: usize) -> Result<()> {
        if n > self.max_payload() {
            return Err(Error::Limit);
        }
        if matches!(self, Self::Data) && n == 0 || self == Self::Window && n != 8 {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}
/// Private data may occur in payload. Never derive Debug/Serialize.
pub struct Frame {
    kind: Kind,
    channel_id: Uuid,
    sequence: u64,
    payload: Vec<u8>,
}
impl Frame {
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn channel_id(&self) -> Uuid {
        self.channel_id
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
    pub fn into_payload(self) -> Vec<u8> {
        self.payload
    }
    pub fn control(&self) -> Result<Control> {
        Control::parse(self.kind, &self.payload)
    }
}
/// Incremental finite reader. Each call accepts only bytes needed for one frame.
/// A rejected frame poisons the stream; callers must close its physical link.
pub struct Decoder {
    header: [u8; limits::HEADER_BYTES],
    used: usize,
    payload: Vec<u8>,
    next: u64,
    failed: bool,
    ended: bool,
}
impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}
impl Decoder {
    pub fn new() -> Self {
        Self {
            header: [0; limits::HEADER_BYTES],
            used: 0,
            payload: Vec::new(),
            next: 1,
            failed: false,
            ended: false,
        }
    }
    pub fn push(&mut self, input: &[u8]) -> Result<(usize, Option<Frame>)> {
        if self.failed || self.ended {
            return Err(Error::Invalid);
        }
        let result = self.read(input);
        if result.is_err() {
            self.failed = true;
            self.payload.clear();
        }
        result
    }
    fn read(&mut self, input: &[u8]) -> Result<(usize, Option<Frame>)> {
        let mut consumed = 0;
        if self.used < limits::HEADER_BYTES {
            let n = input.len().min(limits::HEADER_BYTES - self.used);
            self.header[self.used..self.used + n].copy_from_slice(&input[..n]);
            self.used += n;
            consumed += n;
            if self.used < limits::HEADER_BYTES {
                return Ok((consumed, None));
            }
        }
        if &self.header[..4] != b"SDB1" || self.header[5..8] != [0; 3] {
            return Err(Error::Invalid);
        }
        let kind = Kind::parse(self.header[4])?;
        let len = u32::from_be_bytes(self.header[8..12].try_into().expect("header")) as usize;
        kind.valid_length(len)?;
        let channel_id = Uuid::from_bytes(self.header[12..28].try_into().expect("header"));
        control::validate_id(channel_id)?;
        let sequence = u64::from_be_bytes(self.header[28..36].try_into().expect("header"));
        if sequence != self.next || sequence == u64::MAX {
            return Err(Error::Invalid);
        }
        let n = (input.len() - consumed).min(len - self.payload.len());
        // Header validated before any peer-selected payload allocation.
        self.payload
            .extend_from_slice(&input[consumed..consumed + n]);
        consumed += n;
        if self.payload.len() < len {
            return Ok((consumed, None));
        }
        if kind != Kind::Data {
            Control::parse(kind, &self.payload)?;
        }
        let frame = Frame {
            kind,
            channel_id,
            sequence,
            payload: std::mem::take(&mut self.payload),
        };
        self.used = 0;
        self.next += 1;
        Ok((consumed, Some(frame)))
    }
    pub fn eof(&mut self) -> Result<()> {
        if self.failed || self.ended || self.used != 0 || !self.payload.is_empty() {
            self.failed = true;
            return Err(Error::Invalid);
        }
        self.ended = true;
        Ok(())
    }
}
#[derive(Clone)]
pub struct Encoder {
    next: u64,
}
impl Default for Encoder {
    fn default() -> Self {
        Self::new()
    }
}
impl Encoder {
    pub fn new() -> Self {
        Self { next: 1 }
    }
    pub fn encode_control(&mut self, id: Uuid, control: &Control) -> Result<Vec<u8>> {
        self.encode(control.kind(), id, &control.encode()?)
    }
    pub fn encode(&mut self, kind: Kind, id: Uuid, payload: &[u8]) -> Result<Vec<u8>> {
        control::validate_id(id)?;
        kind.valid_length(payload.len())?;
        if self.next == u64::MAX {
            return Err(Error::Limit);
        }
        if kind != Kind::Data {
            Control::parse(kind, payload)?;
        }
        let mut bytes = Vec::with_capacity(limits::HEADER_BYTES + payload.len());
        bytes.extend_from_slice(b"SDB1");
        bytes.push(kind as u8);
        bytes.extend_from_slice(&[0; 3]);
        bytes.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        bytes.extend_from_slice(id.as_bytes());
        bytes.extend_from_slice(&self.next.to_be_bytes());
        bytes.extend_from_slice(payload);
        self.next += 1;
        Ok(bytes)
    }
}
