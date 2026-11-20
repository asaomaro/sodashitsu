use super::*;
use sodashitsu_protocol::project_exec::Output;
use std::{collections::VecDeque, future::pending, os::linux::net::SocketAddrExt};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::UnixListener,
};
use wire::{Kind, State};

const ID: &str = "3aca9f7e-b179-4c0f-b9b7-5c3bc09b6eba";

fn args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

fn start() -> wire::Request {
    parse(&args(&[
        "--id",
        ID,
        "--timeout",
        "1000",
        "--",
        "printf test",
    ]))
    .unwrap()
}

fn output() -> Output {
    Output {
        stdout: "test".into(),
        stderr: String::new(),
        stdout_truncated: false,
        stderr_truncated: false,
    }
}

#[test]
fn command_inputs_and_controls_are_bounded() {
    for invalid in [
        vec!["--", "a", "b"],
        vec!["--", " "],
        vec!["--cwd", "../other", "--", "a"],
        vec!["--cwd", "/absolute", "--", "a"],
        vec!["--timeout", "0", "--", "a"],
        vec!["--timeout", "300001", "--", "a"],
        vec!["--timeout", "1", "--timeout", "2", "--", "a"],
        vec!["--id", "00000000-0000-0000-0000-000000000000", "--", "a"],
        vec!["status", ID, "extra"],
    ] {
        assert_eq!(parse(&args(&invalid)).err().unwrap().code, 2, "{invalid:?}");
    }
    let request = parse(&args(&[
        "--cwd=-nested",
        "--timeout=300000",
        "--id",
        ID,
        "--",
        "a",
    ]))
    .unwrap();
    assert_eq!(request.exec_id.to_string(), ID);
    assert!(matches!(
        request.operation,
        wire::Operation::Start { directory, timeout, .. }
            if directory.as_str() == "-nested" && timeout.duration() == Duration::from_secs(300)
    ));
    for (action, kind) in [("status", Kind::Status), ("cancel", Kind::Cancel)] {
        let request = parse(&args(&[action, ID])).unwrap();
        assert_eq!(request.exec_id.to_string(), ID);
        assert_eq!(request.operation.kind(), kind);
    }
}

#[tokio::test(start_paused = true)]
async fn interrupt_during_start_waits_for_settlement_then_cancels_once() {
    let mut actions = Vec::new();
    let expected = start().operation.input_version().unwrap();
    let mut results = VecDeque::from([
        Attempt::Unknown,
        Attempt::Refused(Rejection::NotFound),
        Attempt::Refused(Rejection::Busy),
        Attempt::Refused(Rejection::Unavailable),
        Attempt::State(State::Accepted),
        Attempt::State(State::Cancelled { output: output() }),
    ]);
    let started_at = Instant::now();
    let report = follow(
        start(),
        wire::Timeout::from_millis(1000).unwrap(),
        started_at,
        sleep(Duration::from_secs(1)),
        async |request, deadline| {
            assert_eq!(request.exec_id.to_string(), ID);
            let kind = request.operation.kind();
            actions.push((kind, Instant::now() - started_at));
            if kind == Kind::Start {
                assert!(request.expected_input.is_none());
                sleep(Duration::from_secs(2)).await;
            } else {
                assert_eq!(request.expected_input.as_ref(), Some(&expected));
                assert_eq!(deadline - started_at, Duration::from_secs(16));
            }
            results.pop_front().unwrap()
        },
    )
    .await;
    assert_eq!(
        actions.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(),
        [
            Kind::Start,
            Kind::Status,
            Kind::Status,
            Kind::Status,
            Kind::Status,
            Kind::Cancel,
        ]
    );
    assert!(actions[1].1 >= Duration::from_secs(2));
    assert_eq!(report.code, 130);
    assert_eq!(report.result["status"], "cancelled");
}

#[tokio::test(start_paused = true)]
async fn interrupt_retries_only_a_proved_unsent_cancel() {
    let mut steps = VecDeque::from([
        (Kind::Start, Attempt::State(State::Accepted)),
        (Kind::Cancel, Attempt::Refused(Rejection::Busy)),
        (Kind::Cancel, Attempt::Refused(Rejection::Unavailable)),
        (Kind::Cancel, Attempt::Unknown),
        (Kind::Status, Attempt::Refused(Rejection::Busy)),
        (
            Kind::Status,
            Attempt::State(State::Cancelled { output: output() }),
        ),
    ]);
    let request = start();
    let expected = request.operation.input_version().unwrap();
    let report = follow(
        request,
        wire::Timeout::from_millis(1000).unwrap(),
        Instant::now(),
        sleep(Duration::from_millis(100)),
        async |request, _| {
            let (kind, answer) = steps.pop_front().unwrap();
            assert_eq!(request.operation.kind(), kind);
            assert_eq!(request.exec_id.to_string(), ID);
            if kind != Kind::Start {
                assert_eq!(request.expected_input.as_ref(), Some(&expected));
            }
            answer
        },
    )
    .await;
    assert!(steps.is_empty());
    assert_eq!(report.code, 130);
    assert_eq!(report.result["status"], "cancelled");
}

#[tokio::test(start_paused = true)]
async fn accepted_at_either_observation_deadline_is_reported_unknown() {
    for interrupt in [None, Some(2), Some(20)] {
        let started_at = Instant::now();
        let mut mutations = Vec::new();
        let report = follow(
            start(),
            wire::Timeout::from_millis(1000).unwrap(),
            started_at,
            async {
                if let Some(seconds) = interrupt {
                    sleep(Duration::from_secs(seconds)).await;
                } else {
                    pending::<()>().await;
                }
            },
            async |request, _| {
                assert_eq!(request.exec_id.to_string(), ID);
                let kind = request.operation.kind();
                if kind.changes_state() {
                    mutations.push(kind);
                }
                Attempt::State(State::Accepted)
            },
        )
        .await;
        assert_eq!(report.code, 1);
        assert_eq!(report.result, json!({"status":"outcome_unknown"}));
        if let Some(seconds) = interrupt {
            assert_eq!(mutations, [Kind::Start, Kind::Cancel]);
            assert_eq!(
                started_at.elapsed(),
                Duration::from_secs(21.min(seconds + 15))
            );
        } else {
            assert_eq!(mutations, [Kind::Start]);
            assert_eq!(started_at.elapsed(), Duration::from_secs(21));
        }
    }
}

#[tokio::test]
async fn a_wrong_identity_after_local_write_cannot_prove_non_submission() {
    for refusal in [true, false] {
        let socket_name = format!("soda-exec-test-{}", sodashitsu_domain::new_id().unwrap());
        let address =
            std::os::unix::net::SocketAddr::from_abstract_name(socket_name.as_bytes()).unwrap();
        let listener = std::os::unix::net::UnixListener::bind_addr(&address).unwrap();
        listener.set_nonblocking(true).unwrap();
        let listener = UnixListener::from_std(listener).unwrap();
        let header = Request::status(
            sodashitsu_protocol::pane_invocation::Target {
                pane_id: sodashitsu_domain::new_id().unwrap(),
                run_id: sodashitsu_domain::new_id().unwrap(),
            },
            Capability::new([17; 32]),
        );
        let client = Client {
            address: SocketAddr::from(address),
            header,
        };
        let host = async move {
            use sodashitsu_protocol::pane_invocation::Reply;
            let (mut socket, _) = listener.accept().await.unwrap();
            let (read, mut write) = socket.split();
            let mut read = BufReader::new(read);
            let mut line = Vec::new();
            read.read_until(b'\n', &mut line).await.unwrap();
            let header = Request::parse(&line).unwrap();
            assert_eq!(Kind::from_operation(&header.operation), Some(Kind::Start));
            write
                .write_all(&Reply::Running(header.target).encode())
                .await
                .unwrap();
            line.clear();
            read.read_until(b'\n', &mut line).await.unwrap();
            let mut reply = wire::Request::parse(Kind::Start, &line).unwrap();
            assert_eq!(reply.exec_id.to_string(), ID);
            if !refusal {
                reply.exec_id =
                    Id::parse(&sodashitsu_domain::new_id().unwrap().to_string()).unwrap();
            }
            let body = reply
                .encode_reply(&wire::Reply::Rejected(Rejection::StalePane))
                .unwrap();
            write.write_all(&body).await.unwrap();
        };
        let (attempt, ()) = tokio::join!(
            client.attempt(start(), Instant::now() + Duration::from_secs(3)),
            host
        );
        assert!(if refusal {
            attempt == Attempt::Refused(Rejection::StalePane)
        } else {
            attempt == Attempt::Unknown
        });
    }
}

#[test]
fn exit_codes_preserve_the_reason_and_observation_is_successful() {
    for (state, code) in [
        (
            State::Exited {
                code: 0,
                output: output(),
            },
            0,
        ),
        (
            State::Exited {
                code: 19,
                output: output(),
            },
            1,
        ),
        (
            State::Signalled {
                signal: 15,
                output: output(),
            },
            1,
        ),
        (State::Cancelled { output: output() }, 130),
        (State::TimedOut { output: output() }, 124),
    ] {
        assert_eq!(Report::state(state.clone(), true).code, code);
        assert_eq!(Report::state(state, false).code, 0);
    }
    let report = Report::refused(Rejection::Unauthorized, Kind::Start);
    assert_eq!(report.code, 1);
    assert_eq!(
        report.result,
        json!({"status":"not_sent","error":"unauthorized"})
    );
}
