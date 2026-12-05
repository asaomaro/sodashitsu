//! Bounded snapshots of this server's Linux host and owned process trees.
//! Collection scans at most 4096 `/proc` entries and follows at most 64 parent links.
use serde::Serialize;
use uuid::Uuid;

pub const MAX_PROCESSES: usize = 256;
pub const MAX_WARNINGS: usize = 16;
pub const MAX_BYTES: usize = 256 * 1024;
pub const SAFE_INTEGER: u64 = 9_007_199_254_740_991;
const MAX_NODES: usize = MAX_PROCESSES * 24 + 256;

fn bounded_text(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}
fn numeric(value: Option<f64>, max: f64) -> bool {
    value.is_none_or(|n| n.is_finite() && n >= 0.0 && n <= max)
}
fn integer(value: Option<u64>) -> bool {
    value.is_none_or(|n| n <= SAFE_INTEGER)
}

#[derive(Clone, Debug, Serialize)]
pub struct System {
    pub version: u8,
    pub sampled_at_ms: u64,
    pub cpu_percent: Option<f64>,
    pub cpu_count: Option<u32>,
    pub physical_cpu_count: Option<u32>,
    pub memory_total_bytes: Option<u64>,
    pub memory_available_bytes: Option<u64>,
    pub server_rss_bytes: Option<u64>,
    pub uptime_seconds: Option<f64>,
    pub load_average: Option<[f64; 3]>,
    pub hostname: Option<String>,
    pub is_wsl: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Process {
    pub id: String,
    pub start_identity: String,
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub group: &'static str,
    pub label: String,
    pub source: &'static str,
    pub platform: &'static str,
    pub pane_id: Option<Uuid>,
    pub cpu_percent: Option<f64>,
    pub rss_bytes: Option<u64>,
    pub threads: Option<u32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Monitor {
    pub version: u8,
    pub sampled_at_ms: u64,
    pub system: System,
    pub processes: Vec<Process>,
    pub partial: bool,
    pub warnings: Vec<String>,
    pub apps_reported: bool,
}

impl System {
    pub fn valid(&self) -> bool {
        self.version == 1
            && (1..=SAFE_INTEGER).contains(&self.sampled_at_ms)
            && numeric(self.cpu_percent, 100.0)
            && self.cpu_count.is_none_or(|n| n > 0)
            && self.physical_cpu_count.is_none_or(|n| n > 0)
            && integer(self.memory_total_bytes)
            && integer(self.memory_available_bytes)
            && integer(self.server_rss_bytes)
            && self
                .memory_total_bytes
                .zip(self.memory_available_bytes)
                .is_none_or(|(total, available)| available <= total)
            && numeric(self.uptime_seconds, SAFE_INTEGER as f64)
            && self.load_average.is_none_or(|values| {
                values
                    .into_iter()
                    .all(|v| numeric(Some(v), SAFE_INTEGER as f64))
            })
            && self
                .hostname
                .as_deref()
                .is_none_or(|name| bounded_text(name, 255))
    }
}
impl Process {
    fn valid(&self) -> bool {
        self.pid != 0
            && bounded_text(&self.id, 128)
            && bounded_text(&self.start_identity, 128)
            && bounded_text(&self.name, 128)
            && bounded_text(&self.label, 320)
            && matches!(self.group, "server" | "agent" | "terminal" | "service")
            && self.source == "server"
            && self.platform == "linux"
            && self.pane_id.is_none_or(|id| !id.is_nil())
            && numeric(self.cpu_percent, 100_000.0)
            && integer(self.rss_bytes)
            && self.threads.is_none_or(|n| n > 0)
    }
}
impl Monitor {
    pub fn valid(&self) -> bool {
        self.version == 1
            && self.sampled_at_ms == self.system.sampled_at_ms
            && self.system.valid()
            && self.processes.len() <= MAX_PROCESSES
            && self.processes.iter().all(Process::valid)
            && self.warnings.len() <= MAX_WARNINGS
            && self
                .warnings
                .iter()
                .all(|warning| bounded_text(warning, 256))
            && !self.apps_reported
    }
}
fn encode(value: &impl Serialize) -> Result<String, crate::json::Error> {
    let value = serde_json::to_value(value).map_err(|_| crate::json::Error::InvalidJson)?;
    crate::json::encode(
        &value,
        crate::json::Limits {
            input_bytes: MAX_BYTES,
            output_bytes: MAX_BYTES,
            max_depth: 8,
            max_nodes: MAX_NODES,
        },
    )
}
impl System {
    pub fn encode_reply(&self, id: u32) -> Result<String, crate::json::Error> {
        if !self.valid() {
            return Err(crate::json::Error::InvalidJson);
        }
        encode(&serde_json::json!({"id":id,"result":self}))
    }
}
impl Monitor {
    pub fn encode_reply(&self, id: u32) -> Result<String, crate::json::Error> {
        if !self.valid() {
            return Err(crate::json::Error::InvalidJson);
        }
        encode(&serde_json::json!({"id":id,"result":self}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn host() -> System {
        System {
            version: 1,
            sampled_at_ms: 123,
            cpu_percent: None,
            cpu_count: None,
            physical_cpu_count: None,
            memory_total_bytes: None,
            memory_available_bytes: None,
            server_rss_bytes: None,
            uptime_seconds: None,
            load_average: None,
            hostname: None,
            is_wsl: false,
        }
    }
    #[test]
    fn validates_nulls_safe_values_and_real_reply_budget() {
        let mut system = host();
        assert!(system.encode_reply(1).is_ok());
        system.cpu_percent = Some(f64::NAN);
        assert!(!system.valid());
        system.cpu_percent = Some(101.0);
        assert!(!system.valid());
        system.cpu_percent = None;
        system.memory_total_bytes = Some(10);
        system.memory_available_bytes = Some(11);
        assert!(!system.valid());
        system.memory_available_bytes = Some(10);
        let row = Process {
            id: "1:2".into(),
            start_identity: "2".into(),
            pid: 1,
            parent_pid: 0,
            name: "soda".into(),
            group: "server",
            label: "Server".into(),
            source: "server",
            platform: "linux",
            pane_id: None,
            cpu_percent: Some(200.0),
            rss_bytes: Some(0),
            threads: Some(1),
        };
        let mut monitor = Monitor {
            version: 1,
            sampled_at_ms: 123,
            system,
            processes: vec![row; MAX_PROCESSES],
            partial: true,
            warnings: vec!["partial".into()],
            apps_reported: false,
        };
        assert!(monitor.encode_reply(7).is_ok());
        monitor.processes[0].cpu_percent = Some(100_001.0);
        assert!(!monitor.valid());
        monitor.processes[0].cpu_percent = None;
        monitor.processes[0].rss_bytes = Some(SAFE_INTEGER + 1);
        assert!(!monitor.valid());
    }
}
