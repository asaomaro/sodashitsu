use serde_json::{Value, json};

pub const REQUEST_BYTES: usize = 4 * 1024 * 1024;
pub const REQUEST_DEPTH: usize = 12;
pub const REQUEST_NODES: usize = 8192;
pub const CONTENT_BYTES: usize = 2 * 1024 * 1024;
pub const TITLE_SCALARS: usize = 80;
pub const NAME_BYTES: usize = 32;
pub const TOTAL: usize = 64;
pub const SERVER_BYTES: usize = 32 * 1024 * 1024;
pub const OWNER_SLOTS: usize = 32;
pub const OWNER_DISPLAYS: usize = 16;
pub const OWNER_BYTES: usize = 8 * 1024 * 1024;
pub const PANELS_PER_PANE: usize = 4;
pub const BANDS_PER_PANE: usize = 2;
pub const TTL_MIN_MS: u64 = 1000;
pub const TTL_MAX_MS: u64 = 86_400_000;
pub const SEND_BYTES: usize = 1024 * 1024;
pub const ACTION_BYTES: usize = 8 * 1024;
pub const DATA_DEPTH: usize = 8;
pub const DATA_NODES: usize = 65_536;
pub const ACTION_FIELDS: usize = 64;
pub const ACTION_KEY_SCALARS: usize = 64;
pub const ACTION_NAME_BYTES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    pub per_second: u64,
    pub burst: u64,
}
pub const SET_RATE: Rate = Rate {
    per_second: 10,
    burst: 10,
};
pub const SET_BYTE_RATE: Rate = Rate {
    per_second: 2 * 1024 * 1024,
    burst: 8 * 1024 * 1024,
};
pub const SEND_RATE: Rate = Rate {
    per_second: 20,
    burst: 20,
};
pub const ACTION_RATE: Rate = Rate {
    per_second: 20,
    burst: 20,
};

/// Service limits, independent of whether a renderer or script is enabled.
pub fn wire() -> Value {
    json!({
        "contentBytes":CONTENT_BYTES,"titleChars":TITLE_SCALARS,
        "panelsPerPane":PANELS_PER_PANE,"bandsPerPane":BANDS_PER_PANE,
        "total":TOTAL,"serverBytes":SERVER_BYTES,
        "ownerSlots":OWNER_SLOTS,"ownerDisplays":OWNER_DISPLAYS,"ownerBytes":OWNER_BYTES,
        "panelSize":{"min":160,"max":800,"default":320},
        "bandSize":{"min":24,"max":96,"default":32},
        "ttlMs":{"min":TTL_MIN_MS,"max":TTL_MAX_MS},
        "setPerSec":SET_RATE.per_second,"setBurst":SET_RATE.burst,
        "setBytesPerSec":SET_BYTE_RATE.per_second,"setBytesBurst":SET_BYTE_RATE.burst,
        "sendBytes":SEND_BYTES,"sendPerSec":SEND_RATE.per_second,"sendBurst":SEND_RATE.burst,
        "actionDataBytes":ACTION_BYTES,"actionPerSec":ACTION_RATE.per_second,
        "actionBurst":ACTION_RATE.burst,"actionFields":ACTION_FIELDS,
        "dataDepth":DATA_DEPTH,"dataNodes":DATA_NODES,"requestLineBytes":REQUEST_BYTES
    })
}
