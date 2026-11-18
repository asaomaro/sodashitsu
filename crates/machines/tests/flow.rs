use sodashitsu_machines::{
    control::Control,
    flow::{ControlQueue, Flow},
    limits,
    wire::Encoder,
};
use uuid::Uuid;
fn id(n: u128) -> Uuid {
    Uuid::from_u128(0xa0000000000040008000000000000000 | n)
}
#[test]
fn accepted_open_ack_can_follow_cancellation_without_reopening_closed_io() {
    let mut flow = Flow::new();
    flow.open(id(1)).unwrap();
    flow.begin_close(id(1)).unwrap();
    flow.opened(id(1)).unwrap();
    let status = flow.status(id(1)).unwrap();
    assert!(status.opened && status.closing);
    assert!(flow.enqueue(id(1), b"never send").is_err());
    assert!(flow.read(id(1), 1).is_err());
    assert!(flow.opened(id(1)).is_err());
    let mut rejected = Flow::new();
    rejected.open(id(2)).unwrap();
    rejected.open_rejected(id(2)).unwrap();
    assert!(rejected.opened(id(2)).is_err());
}
#[test]
fn rejected_open_and_cancel_cross_without_inventing_or_losing_actual_close_ack() {
    let mut responder = Flow::new();
    responder.remember_rejected(id(1)).unwrap();
    assert!(responder.is_empty());
    responder.close_rejected(id(1)).unwrap();
    assert!(responder.close_rejected(id(1)).is_err());
    assert!(responder.close_rejected(id(2)).is_err());
    assert!(responder.open(id(1)).is_err());
    let mut caller = Flow::new();
    caller.open(id(1)).unwrap();
    caller.begin_close(id(1)).unwrap();
    caller.start_close(id(1)).unwrap();
    caller.open_rejected(id(1)).unwrap();
    assert!(caller.status(id(1)).unwrap().rejected);
    caller.settled(id(1)).unwrap();
    assert!(caller.release(id(1)).is_err());
    caller.close_written(id(1)).unwrap();
    assert!(caller.release(id(1)).is_err());
    caller.peer_closed(id(1)).unwrap();
    caller.release(id(1)).unwrap();
    let mut unsent = Flow::new();
    unsent.open(id(1)).unwrap();
    unsent.begin_close(id(1)).unwrap();
    unsent.open_rejected(id(1)).unwrap();
    unsent.settled(id(1)).unwrap();
    unsent.release(id(1)).unwrap();
}
#[test]
fn definitive_unopened_rejection_needs_actual_stream_drop_but_no_invented_close_ack() {
    let mut a = Flow::new();
    let mut b = Flow::new();
    a.open(id(1)).unwrap();
    b.remember_rejected(id(1)).unwrap();
    assert!(b.is_empty());
    assert!(b.open(id(1)).is_err());
    a.open_rejected(id(1)).unwrap();
    assert!(a.status(id(1)).unwrap().rejected);
    assert!(a.release(id(1)).is_err());
    assert!(a.peer_close(id(1)).is_err());
    a.settled(id(1)).unwrap();
    a.release(id(1)).unwrap();
    assert!(a.open(id(1)).is_err());
    let mut c = opened();
    assert!(c.open_rejected(id(1)).is_err());
    for n in 2..=4096 {
        b.remember_rejected(id(n)).unwrap();
    }
    assert!(b.remember_rejected(id(4097)).is_err());
}
fn opened() -> Flow {
    let mut f = Flow::new();
    f.open(id(1)).unwrap();
    f.opened(id(1)).unwrap();
    f
}
fn retire(f: &mut Flow, n: u128) {
    f.begin_close(id(n)).unwrap();
    f.start_close(id(n)).unwrap();
    f.close_written(id(n)).unwrap();
    f.peer_closed(id(n)).unwrap();
    f.settled(id(n)).unwrap();
    f.release(id(n)).unwrap();
}
#[test]
fn finite_slots_require_open_ack_and_never_reuse_ids() {
    let mut f = Flow::new();
    assert!(f.open(Uuid::nil()).is_err());
    f.open(id(1)).unwrap();
    assert!(f.enqueue(id(1), b"x").is_err());
    assert!(f.receive(id(1), b"x").is_err());
    f.opened(id(1)).unwrap();
    assert!(f.opened(id(1)).is_err());
    assert!(f.open(id(1)).is_err());
    assert!(f.enqueue(id(999), b"x").is_err());
    for n in 2..=16 {
        f.open(id(n)).unwrap();
    }
    assert!(f.open(id(17)).is_err());
    retire(&mut f, 1);
    assert_eq!(f.len(), 15);
    assert!(f.open(id(1)).is_err());
    f.open(id(17)).unwrap();
    assert_eq!(f.len(), 16);
    let mut f = Flow::new();
    for n in 1..=limits::LIFETIME_CHANNELS as u128 {
        f.open(id(n)).unwrap();
        retire(&mut f, n);
    }
    assert!(f.is_empty());
    assert!(f.open(id(5000)).is_err());
}
#[test]
fn outgoing_credit_counts_queued_inflight_and_written_until_consumed() {
    let mut f = opened();
    let chunk = vec![7; 16384];
    for _ in 0..4 {
        f.enqueue(id(1), &chunk).unwrap();
    }
    assert!(f.enqueue(id(1), b"x").is_err());
    let write = f.take_data().unwrap();
    assert_eq!(write.bytes(), chunk);
    assert!(f.take_data().is_none());
    assert!(f.enqueue(id(1), b"x").is_err());
    f.data_written(write).unwrap();
    assert!(f.enqueue(id(1), b"x").is_err());
    assert!(f.window(id(1), 16385).is_err());
    assert!(f.window(id(1), 0).is_err());
    f.window(id(1), 16384).unwrap();
    assert!(f.window(id(1), 16384).is_err());
    assert!(f.window(id(1), 1).is_err());
    f.enqueue(id(1), &chunk).unwrap();
    assert!(f.enqueue(id(1), b"x").is_err());
}
#[test]
fn early_window_never_frees_credit_before_actual_write_completion() {
    let mut f = opened();
    for _ in 0..4 {
        f.enqueue(id(1), &vec![7; 16384]).unwrap();
    }
    let write = f.take_data().unwrap();
    f.window(id(1), 16384).unwrap();
    assert!(f.enqueue(id(1), b"x").is_err());
    assert!(f.window(id(1), 16385).is_err());
    assert!(f.window(id(1), 16384).is_err());
    f.data_written(write).unwrap();
    f.enqueue(id(1), &vec![7; 16384]).unwrap();
}
#[test]
fn incoming_credit_is_returned_only_by_actual_reads_and_is_cumulative() {
    let mut f = opened();
    for _ in 0..4 {
        f.receive(id(1), &vec![0; 16384]).unwrap();
    }
    assert!(f.receive(id(1), b"x").is_err());
    let (bytes, n) = f.read(id(1), 3).unwrap().unwrap();
    assert_eq!(bytes, vec![0; 3]);
    assert_eq!(n, 3);
    f.receive(id(1), b"xyz").unwrap();
    assert!(f.receive(id(1), b"x").is_err());
    let mut all = bytes;
    let mut consumed = 3;
    while let Some((bytes, n)) = f.read(id(1), usize::MAX).unwrap() {
        assert!(bytes.len() <= 16384);
        consumed += bytes.len() as u64;
        assert_eq!(n, consumed);
        all.extend(bytes);
    }
    assert_eq!(all.len(), 65539);
    assert_eq!(&all[65536..], b"xyz");
    assert!(f.read(id(1), 0).is_err());
}
#[test]
fn one_byte_frames_use_bounded_byte_rings_and_preserve_stream_order() {
    let mut f = opened();
    for n in 0..65536 {
        let b = (n % 251) as u8;
        f.enqueue(id(1), &[b]).unwrap();
        f.receive(id(1), &[b]).unwrap();
    }
    assert!(f.enqueue(id(1), b"x").is_err());
    assert!(f.receive(id(1), b"x").is_err());
    let mut sent = Vec::new();
    while let Some(w) = f.take_data() {
        sent.extend_from_slice(w.bytes());
        f.data_written(w).unwrap();
    }
    let mut read = Vec::new();
    while let Some((b, _)) = f.read(id(1), 1).unwrap() {
        read.extend(b);
    }
    let expected: Vec<_> = (0..65536).map(|n| (n % 251) as u8).collect();
    assert_eq!(sent, expected);
    assert_eq!(read, expected);
}
#[test]
fn fair_writer_does_not_let_one_busy_channel_starve_another() {
    let mut f = opened();
    f.open(id(2)).unwrap();
    f.opened(id(2)).unwrap();
    for _ in 0..4 {
        f.enqueue(id(1), &vec![1; 16384]).unwrap();
        f.enqueue(id(2), &vec![2; 16384]).unwrap();
    }
    for expected in [1, 2, 1, 2, 1, 2, 1, 2] {
        let w = f.take_data().unwrap();
        assert_eq!(w.channel_id(), id(expected));
        f.data_written(w).unwrap();
    }
    assert!(f.take_data().is_none());
}
#[test]
fn half_close_preserves_queued_request_and_later_response() {
    let mut f = opened();
    f.enqueue(id(1), b"request").unwrap();
    f.finish_send(id(1)).unwrap();
    assert!(f.enqueue(id(1), b"late").is_err());
    assert!(!f.half_close_ready(id(1)).unwrap());
    let w = f.take_data().unwrap();
    assert!(!f.half_close_ready(id(1)).unwrap());
    f.data_written(w).unwrap();
    assert!(f.half_close_ready(id(1)).unwrap());
    f.start_half_close(id(1)).unwrap();
    f.half_close_written(id(1)).unwrap();
    assert!(!f.half_close_ready(id(1)).unwrap());
    f.receive(id(1), b"response").unwrap();
    f.peer_half_close(id(1)).unwrap();
    assert!(!f.read_eof(id(1)).unwrap());
    assert!(f.receive(id(1), b"late").is_err());
    assert_eq!(f.read(id(1), 100).unwrap().unwrap().0, b"response");
    assert!(f.read_eof(id(1)).unwrap());
    assert!(f.peer_half_close(id(1)).is_err());
}
#[test]
fn close_purges_unsent_but_waits_actual_write_ack_and_stream_settlement() {
    let mut f = opened();
    f.enqueue(id(1), &vec![1; 32768 / 2]).unwrap();
    f.enqueue(id(1), b"unsent").unwrap();
    let w = f.take_data().unwrap();
    f.begin_close(id(1)).unwrap();
    assert!(f.take_data().is_none());
    assert!(f.close_written(id(1)).is_err());
    assert!(f.settled(id(1)).is_err());
    assert!(f.release(id(1)).is_err());
    f.data_written(w).unwrap();
    f.start_close(id(1)).unwrap();
    f.close_written(id(1)).unwrap();
    assert!(f.release(id(1)).is_err());
    f.peer_closed(id(1)).unwrap();
    assert!(f.release(id(1)).is_err());
    f.settled(id(1)).unwrap();
    f.release(id(1)).unwrap();
    assert!(f.open(id(1)).is_err());
}
#[test]
fn peer_close_cannot_acknowledge_a_still_running_write() {
    let mut f = opened();
    f.enqueue(id(1), b"out").unwrap();
    let w = f.take_data().unwrap();
    f.peer_close(id(1)).unwrap();
    assert!(f.closed_written(id(1)).is_err());
    assert!(f.release(id(1)).is_err());
    f.data_written(w).unwrap();
    f.closed_written(id(1)).unwrap();
    assert!(f.release(id(1)).is_err());
    f.settled(id(1)).unwrap();
    f.release(id(1)).unwrap();
}
#[test]
fn closing_tolerates_only_bounded_preexisting_data_and_both_close_acks() {
    let mut f = opened();
    f.begin_close(id(1)).unwrap();
    f.start_close(id(1)).unwrap();
    f.close_written(id(1)).unwrap();
    for _ in 0..4 {
        f.receive(id(1), &vec![1; 16384]).unwrap();
    }
    assert!(f.receive(id(1), b"x").is_err());
    assert!(f.read(id(1), 1).is_err());
    f.peer_close(id(1)).unwrap();
    assert!(f.receive(id(1), b"x").is_err());
    f.closed_written(id(1)).unwrap();
    f.settled(id(1)).unwrap();
    assert!(f.release(id(1)).is_err());
    f.peer_closed(id(1)).unwrap();
    f.release(id(1)).unwrap();
}
#[test]
fn failed_data_write_is_not_success_or_early_slot_release() {
    let mut f = opened();
    f.enqueue(id(1), b"write").unwrap();
    let w = f.take_data().unwrap();
    f.data_failed(w).unwrap();
    assert!(f.window(id(1), 5).is_err());
    assert!(f.release(id(1)).is_err());
    assert!(f.enqueue(id(1), b"new").is_err());
    retire(&mut f, 1);
}
#[test]
fn control_queue_counts_inflight_and_assigns_global_sequence_at_send_time() {
    let mut q = ControlQueue::new();
    let ping = Control::Ping { id: id(9) };
    for _ in 0..128 {
        q.push(id(1), &ping).unwrap();
    }
    assert!(q.push(id(1), &ping).is_err());
    let item = q.take().unwrap();
    assert!(q.take().is_none());
    assert!(q.push(id(1), &ping).is_err());
    let mut enc = Encoder::new();
    let frame = enc
        .encode(item.kind(), item.channel_id(), item.payload())
        .unwrap();
    assert_eq!(&frame[28..36], &1u64.to_be_bytes());
    q.settled(item).unwrap();
    q.push(id(1), &ping).unwrap();
    let mut n = 0;
    while let Some(item) = q.take() {
        q.settled(item).unwrap();
        n += 1;
    }
    assert_eq!(n, 128);
    assert!(!q.pending());
    assert!(q.push(Uuid::nil(), &ping).is_err());
    let connect = Control::Connect {
        state_dir: sodashitsu_machines::RemoteDirectory::parse(&format!("/{}", "x".repeat(4095)))
            .unwrap(),
    };
    let mut q = ControlQueue::new();
    for _ in 0..128 {
        if q.push(id(1), &connect).is_err() {
            break;
        }
    }
    assert!(q.push(id(1), &connect).is_err());
}

#[test]
fn early_closed_ack_waits_real_close_write_and_stream_settlement() {
    let mut f = opened();
    f.begin_close(id(1)).unwrap();
    assert!(f.peer_closed(id(1)).is_err());
    f.start_close(id(1)).unwrap();
    // The peer saw actual Close bytes; reader event precedes writer completion.
    f.peer_closed(id(1)).unwrap();
    f.settled(id(1)).unwrap();
    assert!(f.release(id(1)).is_err());
    f.close_written(id(1)).unwrap();
    f.release(id(1)).unwrap();
}

#[test]
fn simultaneous_close_cannot_release_its_unfinished_local_write_or_ack() {
    let mut f = opened();
    f.begin_close(id(1)).unwrap();
    f.start_close(id(1)).unwrap();
    f.peer_close(id(1)).unwrap();
    f.closed_written(id(1)).unwrap();
    f.settled(id(1)).unwrap();
    assert!(f.release(id(1)).is_err());
    f.close_written(id(1)).unwrap();
    assert!(f.release(id(1)).is_err());
    f.peer_closed(id(1)).unwrap();
    f.release(id(1)).unwrap();
}

#[test]
fn stream_partial_credit_and_readonly_status_follow_actual_flow() {
    let mut f = opened();
    assert_eq!(f.writable(id(1)).unwrap(), 65536);
    for _ in 0..4 {
        f.enqueue(id(1), &vec![0; 16384]).unwrap();
    }
    assert_eq!(f.writable(id(1)).unwrap(), 0);
    let write = f.take_data().unwrap();
    assert!(f.status(id(1)).unwrap().in_flight);
    f.data_written(write).unwrap();
    f.window(id(1), 3).unwrap();
    assert_eq!(f.writable(id(1)).unwrap(), 3);
    f.enqueue(id(1), b"abc").unwrap();
    assert_eq!(f.writable(id(1)).unwrap(), 0);
    f.begin_close(id(1)).unwrap();
    assert!(f.status(id(1)).unwrap().closing);
    assert!(f.writable(id(1)).is_err());
}

#[test]
fn consumed_status_is_not_faked_by_receive_or_purging_unread_data() {
    let mut f = opened();
    f.receive(id(1), b"body").unwrap();
    f.peer_half_close(id(1)).unwrap();
    assert!(!f.status(id(1)).unwrap().incoming_consumed_all);
    f.begin_close(id(1)).unwrap();
    let status = f.status(id(1)).unwrap();
    assert!(status.incoming_empty);
    assert!(!status.incoming_consumed_all);
    let mut f = opened();
    f.enqueue(id(1), b"sent").unwrap();
    let w = f.take_data().unwrap();
    f.data_written(w).unwrap();
    assert!(!f.status(id(1)).unwrap().outgoing_consumed_all);
    f.window(id(1), 4).unwrap();
    assert!(f.status(id(1)).unwrap().outgoing_consumed_all);
}

#[test]
fn started_half_close_records_completion_after_peer_close_without_early_settlement() {
    let mut f = opened();
    f.finish_send(id(1)).unwrap();
    f.start_half_close(id(1)).unwrap();
    f.peer_close(id(1)).unwrap();
    assert!(f.status(id(1)).unwrap().in_flight);
    assert!(f.settled(id(1)).is_err());
    assert!(f.closed_written(id(1)).is_err());
    f.half_close_written(id(1)).unwrap();
    assert!(f.status(id(1)).unwrap().outgoing_eof);
    f.closed_written(id(1)).unwrap();
    f.settled(id(1)).unwrap();
    f.release(id(1)).unwrap();
}
