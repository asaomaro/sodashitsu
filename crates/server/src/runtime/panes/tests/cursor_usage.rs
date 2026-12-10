//! Real PTY/peer coverage for Cursor parent-hook usage admission.
use super::{pane_question_ws::Socket, *};
use sodashitsu_agent_usage::Sources;
use sodashitsu_protocol::{
    agent_report::{CursorSessionId, Event},
    cursor_usage_report::{Counters, Effort, GenerationId, ModelLabel, Report},
    pane_invocation::Operation as Invocation,
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, time::Duration};
use tokio::time::{sleep, timeout};

const SESSION: &str = "11111111-1111-4111-8111-111111111111";
const OTHER: &str = "22222222-2222-4222-8222-222222222222";
const WAIT: Duration = Duration::from_secs(8);

fn after(session: &str, output: u64) -> Report {
    Report {
        session: CursorSessionId::parse(session).unwrap(),
        generation: GenerationId::parse("fixture-generation").unwrap(),
        counters: Some(Counters {
            input: 100,
            output,
            cache_read: 10,
            cache_write: 5,
        }),
        model: Some(ModelLabel::parse("fixture-model").unwrap()),
        effort: Some(Effort::parse("high").unwrap()),
    }
}

async fn step(root: &Path, number: usize, request: &Request) -> Reply {
    fs::write(
        root.join(format!("cursor-usage-{number}-request")),
        request.encode(),
    )
    .unwrap();
    fs::write(root.join(format!("cursor-usage-{number}-trigger")), []).unwrap();
    let output = root.join(format!("cursor-usage-{number}-reply"));
    timeout(WAIT, async {
        while !output.exists() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("actor hook did not finish");
    Reply::parse(&fs::read(output).unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn headless_start_usage_and_conflict_revoke_only_the_numeric_snapshot() {
    let f = AgentHttpFixture::with_shell().await;
    let shared = f.server.shared.clone();
    let record = f
        .root
        .join(".cursor/projects/group/agent-transcripts")
        .join(SESSION)
        .join(format!("{SESSION}.jsonl"));
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    fs::write(&record, b"{\"role\":\"user\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"fixture\"}]}}\n").unwrap();
    shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let bin = f.root.join("cursor-usage-bin");
    fs::create_dir_all(&bin).unwrap();
    let actor = bin.join("cursor-agent");
    let c = f.root.join("cursor-usage-actor.c");
    fs::write(&c, r#"#include <unistd.h>
#include <sys/wait.h>
#include <stdio.h>
#include <string.h>
int main(int n,char **v) {
 if(n!=3 || strcmp(v[1],"--resume") || getpid()!=getpgrp() || getsid(0)!=getpid()) return 2;
 FILE *f=fopen("cursor-usage-ready","w"); if(!f)return 3; fclose(f);
 for(int i=0;i<6;i++) {
  char path[96], index[16]; snprintf(path,sizeof(path),"cursor-usage-%d-trigger",i); snprintf(index,sizeof(index),"%d",i);
  while(access(path,F_OK)) usleep(10000);
  pid_t p=fork(); if(p==0) { execl("/usr/bin/python3","python3","cursor-usage-hook.py",index,(char*)0); _exit(4); }
  int status=0; if(p<0 || waitpid(p,&status,0)!=p || !WIFEXITED(status) || WEXITSTATUS(status)!=0)return 5;
 }
 while(access("cursor-usage-stop",F_OK)) usleep(10000);
 return 0;
}
"#).unwrap();
    fs::write(
        f.root.join("cursor-usage-hook.py"),
        r#"import os,pathlib,socket,sys
prefix='cursor-usage-'+sys.argv[1]
with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
 peer.connect('\0'+os.environ['SODA_PANE_SOCKET'])
 peer.sendall(pathlib.Path(prefix+'-request').read_bytes())
 reply=peer.makefile('rb').readline()
 temp=pathlib.Path(prefix+'-reply.tmp')
 temp.write_bytes(reply)
 os.replace(temp,prefix+'-reply')
"#,
    )
    .unwrap();
    assert!(
        std::process::Command::new("cc")
            .arg(&c)
            .arg("-o")
            .arg(&actor)
            .status()
            .unwrap()
            .success()
    );
    fs::set_permissions(&actor, fs::Permissions::from_mode(0o700)).unwrap();
    shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    let mut socket = Socket::open(&f, &f.cookie).await;
    let started = socket.call("agent_resume", Some(json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":"cursor","session_id":SESSION}))).await;
    let pane: Uuid = started["result"]["pane_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let run: Uuid = started["result"]["run_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    timeout(WAIT, async {
        while !f.root.join("cursor-usage-ready").exists() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let (_, mut request) = child_scope(&f.server, &f.secret(), pane).await;
    assert_eq!(request.target.run_id, run);
    socket.close().await;
    request.operation = Invocation::AgentReport(Event::CursorStart {
        session: CursorSessionId::parse(SESSION).unwrap(),
    });
    assert_eq!(
        step(&f.root, 0, &request).await,
        Reply::ReportAccepted(request.target)
    );
    // No usage read, source watch, HTTP usage, or WS usage has occurred before this after.
    request.operation = Invocation::CursorUsageReport(after(OTHER, 20));
    assert_eq!(
        step(&f.root, 1, &request).await,
        Reply::Rejected(Failure::StalePane)
    );
    request.operation = Invocation::CursorUsageReport(after(SESSION, 20));
    assert_eq!(
        step(&f.root, 2, &request).await,
        Reply::ReportAccepted(request.target)
    );
    let mut socket = Socket::open(&f, &f.cookie).await;
    let target = json!({"workspace_id":f.workspace,"pane_id":pane,"run_id":run});
    let first = socket.call("agent_usage", Some(target.clone())).await;
    assert_eq!(first["result"]["usage"]["tokens"]["total"], 120, "{first}");
    let observed = sodashitsu_agent_observation::Request::new(f.workspace, pane, run).unwrap();
    let caller = shared.agents.caller(f.secret()).unwrap();
    let held = shared
        .panes
        .usage_scope(
            shared.agents.bind(caller, observed).unwrap(),
            shared.actor.as_ref(),
        )
        .await
        .unwrap();
    assert_eq!(held.cursor_usage().unwrap().tokens.unwrap().total, 120);
    let connection = shared
        .clients
        .connection(&shared.auth, f.secret(), socket.id.parse().unwrap())
        .unwrap();
    assert!(
        held.publish_report(&connection, None, || held.publish_usage(|| Ok(())))
            .is_ok()
    );
    assert!(held.publish_usage_http(|| Ok(())).is_ok());

    // Exercise only Hub's ticket-generation check here. The origin copied by
    // the test helper is not evidence of a second kernel peer capture.
    let (_, mut ticket_request) = child_scope(&f.server, &f.secret(), pane).await;
    ticket_request.operation = Invocation::CursorUsageReport(after(SESSION, 20));
    let authenticated = crate::runtime::pane_invocation::Authenticated::for_test(
        ticket_request,
        tokio::time::Instant::now() + Duration::from_secs(30),
    );
    let mut positive = shared
        .panes
        .cursor_ticket(authenticated)
        .await
        .unwrap_or_else(|_| panic!("ticket was not captured"));
    positive.use_cursor_ticket_origin_for_test();
    assert_eq!(
        shared.panes.current_invocation(positive).await,
        Reply::ReportAccepted(request.target)
    );
    let (_, mut ticket_request) = child_scope(&f.server, &f.secret(), pane).await;
    ticket_request.operation = Invocation::CursorUsageReport(after(SESSION, 20));
    let authenticated = crate::runtime::pane_invocation::Authenticated::for_test(
        ticket_request,
        tokio::time::Instant::now() + Duration::from_secs(30),
    );
    let mut stale = shared
        .panes
        .cursor_ticket(authenticated)
        .await
        .unwrap_or_else(|_| panic!("ticket was not captured"));
    stale.use_cursor_ticket_origin_for_test();

    request.operation = Invocation::CursorUsageReport(after(SESSION, 21));
    assert_eq!(
        step(&f.root, 3, &request).await,
        Reply::ReportAccepted(request.target)
    );
    assert!(
        held.publish_report(&connection, None, || held.publish_usage(|| Ok(())))
            .is_err()
    );
    assert!(held.publish_usage_http(|| Ok(())).is_err());
    let second = socket.call("agent_usage", Some(target.clone())).await;
    assert!(second["result"]["usage"]["tokens"].is_null(), "{second}");
    assert_eq!(second["result"]["usage"]["model"], "fixture-model");
    let http = f.post("usage").json(&target).send().await.unwrap();
    assert_eq!(http.status(), StatusCode::OK);
    let second_http: Value = http.json().await.unwrap();
    assert!(second_http["usage"]["tokens"].is_null());

    // Change away and back to the same UUID: the old ticket must not apply to
    // the new parent report generation, despite having the same session ID.
    request.operation = Invocation::AgentReport(Event::CursorStart {
        session: CursorSessionId::parse(OTHER).unwrap(),
    });
    assert_eq!(
        step(&f.root, 4, &request).await,
        Reply::ReportAccepted(request.target)
    );
    request.operation = Invocation::AgentReport(Event::CursorStart {
        session: CursorSessionId::parse(SESSION).unwrap(),
    });
    assert_eq!(
        step(&f.root, 5, &request).await,
        Reply::ReportAccepted(request.target)
    );
    assert_eq!(
        shared.panes.current_invocation(stale).await,
        Reply::Rejected(Failure::StalePane)
    );
    fs::write(f.root.join("cursor-usage-stop"), []).unwrap();
    socket.close().await;
    f.finish().await;
}
