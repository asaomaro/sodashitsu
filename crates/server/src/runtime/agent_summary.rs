//! Bounded state for native conversation summaries.
#[cfg(target_os = "linux")]
pub(super) mod catalog;
#[cfg(target_os = "linux")]
mod executor;
#[cfg(target_os = "linux")]
mod jobs;
#[cfg(target_os = "linux")]
pub(super) use jobs::{
    Authority, Mode, NoticeState, Plan, Published, ReportJob, ReportPrepared, Service,
    SpawnAuthority,
};
#[cfg(all(test, target_os = "linux"))]
pub(super) use jobs::{Input, Point};
pub(super) mod record;
pub(super) mod sessions;
pub(super) mod settings;

#[cfg(test)]
pub(super) fn fixture_process_alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .is_some_and(|stat| {
            stat.rsplit_once(") ")
                .is_some_and(|(_, fields)| !fields.starts_with(['Z', 'X']))
        })
}
