//! Actual mux retirement before the approval worker releases its permits.
use crate::runtime::bridge::stream::MuxStream;

/// The caller first closes admission/row gates and settles any already
/// accepted tracked PTY job. Capture these futures before dropping the stream.
/// On a physical failure the driver drain, not merely a map removal, is the
/// completion boundary.
pub(super) async fn retire(stream: MuxStream) {
    let retired = stream.retired();
    let physical_drained = stream.physical_drained();
    drop(stream);
    if !retired.await {
        physical_drained.await;
    }
}
