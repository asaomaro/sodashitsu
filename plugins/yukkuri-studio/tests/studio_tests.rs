use serde_json::{Value, json};
use sodashitsu_extension_package::Manifest;
use std::collections::VecDeque;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;

use yukkuri_studio::{
    audit::{AUDIT_DIRECTORY, audit_evidence, audit_hash, load_audit},
    audit_ui::audit_ui,
    completion::{completion_labels, completion_state, invalidate_completion},
    delivery::{delivery_fields, delivery_options, delivery_summary, script_video_type},
    import::{import_productions, scan_productions},
    instructions::{
        PostInstructionOptions, confirm_instruction_finished, instruction_history, post_instruction,
    },
    model::{
        artifact_name, artifact_path, concurrency_limit, create_project, folder_within, init, load,
        preview_size_limit, project_of, project_of_mut, set_project_folder, set_review, set_stage,
        update, video_folder_name,
    },
    notifications::{PaneScope, send_notification_with},
    operation_state::{WorkerInfo, operation_block},
    path_migrations::migrated_path,
    playlist_routing::{apply_playlist_routing, read_playlist_routing},
    preview::preview_popup,
    production_controls::{html_identity, record_html_review, request_manual_delivery, same_html},
    requests::{
        SodaRunner, bind_supervisor, confirm_worker, finish_project, orchestration_tick,
        queue_project, register_plan, retry_request, start_supervisor, submit_normal_request,
        submit_request, worker_capacity,
    },
    search::{production_status, search_options, search_projects},
    series::{assert_dialogue_job, is_mv, series_of},
    session_controls::{end_session, resume_session},
    sessions::{capture_sessions, register_session},
    sha256_hex,
    studio::main_cli,
    tasks::write_task,
    thumbnails::{detect_mime, read_thumbnail, thumbnail_descriptor},
    ui::{AgentKind, RenderContext, band_ui, library_ui},
    youtube_feedback::{
        YoutubeApi, add_to_playlist, change_memberships, fetch_playlist_items,
        load_youtube_replies, membership_token, parent_hash, playlist_posting_instruction,
        playlist_view, refresh_memberships, refresh_playlists, refresh_youtube,
        refresh_youtube_summaries, reply_suggestion, save_playlist_targets, save_youtube_draft,
        send_youtube_reply, youtube_view,
    },
    youtube_ui::{playlist_membership_text, playlists_ui, youtube_ui},
};

struct TempWorkspace {
    dir: PathBuf,
}

impl TempWorkspace {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("yukkuri-studio-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let dir = fs::canonicalize(&dir).unwrap();
        Self { dir }
    }

    fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

struct MockSoda {
    calls: Mutex<Vec<Vec<String>>>,
    handler: Box<dyn Fn(&[&str]) -> yukkuri_studio::Result<Value> + Send + Sync>,
}

impl MockSoda {
    fn new<F>(f: F) -> Self
    where
        F: Fn(&[&str]) -> yukkuri_studio::Result<Value> + Send + Sync + 'static,
    {
        Self {
            calls: Mutex::new(Vec::new()),
            handler: Box::new(f),
        }
    }

    fn recorded(&self) -> Vec<Vec<String>> {
        self.calls.lock().unwrap().clone()
    }
}

impl SodaRunner for MockSoda {
    fn run(&self, args: &[&str]) -> yukkuri_studio::Result<Value> {
        self.calls
            .lock()
            .unwrap()
            .push(args.iter().map(|s| (*s).to_owned()).collect());
        (self.handler)(args)
    }
}

struct MockYoutube {
    responses: Mutex<VecDeque<yukkuri_studio::Result<Value>>>,
    calls: Mutex<Vec<Value>>,
}

impl MockYoutube {
    fn new(responses: Vec<yukkuri_studio::Result<Value>>) -> Self {
        Self {
            responses: Mutex::new(responses.into()),
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl YoutubeApi for MockYoutube {
    fn call(&self, _root: &Path, payload: &Value) -> yukkuri_studio::Result<Value> {
        self.calls.lock().unwrap().push(payload.clone());
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected youtube api call")
    }
}

#[test]
fn native_manifest_validates_with_extension_package() {
    let raw = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("soda-plugin.json")).unwrap();
    let manifest = Manifest::parse(&raw).expect("manifest must parse cleanly");
    assert_eq!(manifest.id(), "yukkuri-studio");
    assert_eq!(manifest.version(), "0.23.0");
    assert_eq!(manifest.kind(), "native");
    assert_eq!(manifest.entry(), "soda-plugin-yukkuri-studio");
}

#[test]
fn model_init_create_stage_review_and_folder_safety() {
    let ws = TempWorkspace::new();
    init(ws.path(), None).unwrap();
    assert!(init(ws.path(), None).is_err());

    assert_eq!(concurrency_limit(None).unwrap(), 2);
    assert_eq!(concurrency_limit(Some(&json!("4"))).unwrap(), 4);
    assert!(concurrency_limit(Some(&json!(0))).is_err());
    assert!(concurrency_limit(Some(&json!(9))).is_err());
    assert_eq!(preview_size_limit(None).unwrap(), 64);
    assert_eq!(preview_size_limit(Some(&json!(0))).unwrap(), 0);
    assert!(preview_size_limit(Some(&json!(-1))).is_err());

    assert_eq!(
        video_folder_name("Why Sky Is Blue", "").unwrap(),
        "why-sky-is-blue"
    );
    assert!(video_folder_name("空はなぜ青い", "").is_err());
    assert_eq!(
        video_folder_name("空はなぜ青い", "sora-wa-naze-aoi").unwrap(),
        "sora-wa-naze-aoi"
    );
    assert!(video_folder_name("x", "12345").is_err());

    let proj = update(ws.path(), |s| {
        create_project(
            ws.path(),
            s,
            "空はなぜ青い",
            "身近な例で説明",
            "",
            "video",
            "sora-aoi",
            "kaisetsu",
            None,
        )
    })
    .unwrap();
    let id = proj["id"].as_str().unwrap();
    assert_eq!(
        proj["workDir"].as_str().unwrap(),
        "videos/kaisetsu/sora-aoi"
    );

    // Duplicate folder name gets -2
    let proj2 = update(ws.path(), |s| {
        create_project(
            ws.path(),
            s,
            "空はなぜ青い2",
            "",
            "",
            "video",
            "sora-aoi",
            "kaisetsu",
            None,
        )
    })
    .unwrap();
    assert_eq!(
        proj2["workDir"].as_str().unwrap(),
        "videos/kaisetsu/sora-aoi-2"
    );

    // Stage & review updates
    update(ws.path(), |s| {
        let p = project_of_mut(s, id)?;
        set_stage(p, "script", "done", "台本OK")?;
        set_review(p, "approved", "全体OK")?;
        Ok(())
    })
    .unwrap();
    let state = load(ws.path()).unwrap();
    let loaded = project_of(&state, id).unwrap();
    assert_eq!(loaded["stages"]["script"]["status"], "done");
    assert_eq!(loaded["review"]["status"], "approved");

    // Folder escape & symlink escape rejection
    assert!(folder_within(ws.path(), "../outside", false).is_err());
    let outside = TempWorkspace::new();
    let link = ws.path().join("videos/escape");
    symlink(outside.path(), &link).unwrap();
    assert!(folder_within(ws.path(), "videos/escape", false).is_err());
    assert!(folder_within(ws.path(), "videos/escape/sub", true).is_err());
}

#[test]
fn delivery_options_and_script_video_type() {
    assert_eq!(
        script_video_type("---\ntitle: Test\npreset: kaisetsu\n---\nhello").as_deref(),
        Some("normal")
    );
    assert_eq!(
        script_video_type("---\ntitle: Test\nformat: short\n---\nhello").as_deref(),
        Some("short")
    );
    assert_eq!(
        script_video_type("---\ntitle: Test\nformat: 縦\n---\nhello").as_deref(),
        Some("short")
    );
    assert_eq!(script_video_type("format: short\nno frontmatter"), None);

    let now = yukkuri_studio::parse_iso_ms("2026-10-12T00:00:00Z").unwrap();
    let ok = delivery_options(
        Some(&json!({
            "videoType": "short",
            "publishMode": "scheduled",
            "publishAt": "2026-10-13T18:00"
        })),
        Some(now),
    )
    .unwrap();
    assert_eq!(ok.video_type, "short");
    assert_eq!(ok.publication.mode, "scheduled");
    assert_eq!(
        ok.publication.publish_at.as_deref(),
        Some("2026-10-13T09:00:00.000Z")
    );

    // Past time rejected
    assert!(
        delivery_options(
            Some(&json!({
                "videoType": "normal",
                "publishMode": "scheduled",
                "publishAt": "2026-10-11T18:00"
            })),
            Some(now),
        )
        .is_err()
    );
    // Invalid calendar date rejected (Feb 30)
    assert!(
        delivery_options(
            Some(&json!({
                "videoType": "normal",
                "publishMode": "scheduled",
                "publishAt": "2027-02-30T10:00"
            })),
            Some(now),
        )
        .is_err()
    );

    let html = delivery_fields(Some(&json!({
        "videoType": "short",
        "publication": { "mode": "scheduled", "publishAt": "2026-10-13T09:00:00.000Z" }
    })));
    assert!(html.contains("2026-10-13T18:00"));
    let sum = delivery_summary(&json!({
        "videoType": "short",
        "publication": { "mode": "unlisted" }
    }));
    assert_eq!(sum.video_type, "ショート動画");
    assert_eq!(sum.publication, "限定公開");
}

#[test]
fn import_dialogue_and_mv_productions() {
    let ws = TempWorkspace::new();
    init(ws.path(), None).unwrap();

    // Dialogue production
    let k_dir = ws.path().join("videos/kaisetsu/demo-video");
    fs::create_dir_all(&k_dir).unwrap();
    fs::write(
        k_dir.join("demo-video.txt"),
        "---\ntitle: デモ解説動画\npreset: kaisetsu\n---\n本文\n",
    )
    .unwrap();
    fs::write(k_dir.join("demo-video.html"), "<html></html>").unwrap();

    // MV production with mv.studio.json
    let mv_dir = ws.path().join("videos/mv/starlight");
    fs::create_dir_all(mv_dir.join("v2")).unwrap();
    fs::write(mv_dir.join("v2/adopted.html"), "<html>mv</html>").unwrap();
    fs::write(
        mv_dir.join("mv.studio.json"),
        json!({ "version": 1, "title": "Starlight MV", "movie": "v2/adopted.html" }).to_string(),
    )
    .unwrap();

    // MV short without manifest but with index.html
    let mv_short = ws.path().join("videos/mv/short/clip-a");
    fs::create_dir_all(&mv_short).unwrap();
    fs::write(mv_short.join("index.html"), "<html>short mv</html>").unwrap();
    fs::write(mv_short.join("README.md"), "# Clip A MV\n").unwrap();

    let scan = scan_productions(ws.path()).unwrap();
    assert_eq!(scan.found.len(), 3);
    assert!(scan.skipped.is_empty());

    let imp = import_productions(ws.path()).unwrap();
    assert_eq!(imp["added"], 3);
    assert_eq!(imp["existing"], 0);

    // Re-import is idempotent
    let imp2 = import_productions(ws.path()).unwrap();
    assert_eq!(imp2["added"], 0);
    assert_eq!(imp2["existing"], 3);

    let state = load(ws.path()).unwrap();
    let mv_proj = state["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["title"] == "Starlight MV")
        .unwrap();
    assert!(is_mv(mv_proj));
    assert!(assert_dialogue_job(mv_proj).is_err());
    let movie = artifact_path(
        ws.path(),
        mv_proj["id"].as_str().unwrap(),
        "movie",
        Some(mv_proj),
    )
    .unwrap();
    assert!(movie.ends_with("videos/mv/starlight/v2/adopted.html"));

    // MV task.md uses MV instructions
    let task_rel = write_task(ws.path(), mv_proj["id"].as_str().unwrap()).unwrap();
    let task_md = fs::read_to_string(ws.path().join(&task_rel)).unwrap();
    assert!(task_md.contains("docs/MV_PRODUCTION.md"));
    assert!(task_md.contains("掛け合い台本・読み確認・VOICEVOX音声合成を要求しない"));
}

#[test]
fn search_filters_nfkc_sorting_and_pagination() {
    let projects = vec![
        json!({
            "id": "p1",
            "title": "ＡＩ解説 10",
            "theme": "テスト",
            "series": "kaisetsu",
            "videoType": "normal",
            "updatedAt": "2026-10-10T00:00:00Z",
            "stages": { "brief": { "status": "done", "note": "" } },
            "review": { "status": "approved", "note": "" },
            "completion": { "video": "created", "upload": "uploaded", "htmlReviewStatus": "approved" }
        }),
        json!({
            "id": "p2",
            "title": "ai解説 2",
            "theme": "ショート",
            "series": "kaisetsu",
            "videoType": "short",
            "updatedAt": "2026-10-12T00:00:00Z",
            "stages": { "brief": { "status": "working", "note": "作業メモ" } },
            "review": { "status": "pending", "note": "" },
            "completion": { "video": "missing", "upload": "missing", "htmlReviewStatus": "pending" }
        }),
    ];

    assert_eq!(production_status(&projects[0]), "pending");
    assert_eq!(production_status(&projects[1]), "working");
    assert_eq!(series_of(&projects[0]), "kaisetsu");

    // NFKC + case-insensitive search
    let res = search_projects(
        &projects,
        Some(&json!({ "query": "ai 解説", "sort": "title" })),
    );
    assert_eq!(res.matched, 2);
    // Natural numeric sort: 2 before 10
    assert_eq!(res.items[0]["id"], "p2");
    assert_eq!(res.items[1]["id"], "p1");

    let short_only = search_projects(&projects, Some(&json!({ "videoType": "short" })));
    assert_eq!(short_only.matched, 1);
    assert_eq!(short_only.items[0]["id"], "p2");

    let opts = search_options(Some(&json!({ "page": 9999 })));
    assert_eq!(opts.page, 500);
}

#[test]
fn completion_state_path_migrations_and_short_source() {
    let ws = TempWorkspace::new();
    init(ws.path(), None).unwrap();

    let main_proj = update(ws.path(), |s| {
        create_project(
            ws.path(),
            s,
            "本編動画",
            "",
            "",
            "honpen",
            "honpen",
            "kaisetsu",
            None,
        )
    })
    .unwrap();
    let main_id = main_proj["id"].as_str().unwrap();
    let main_dir = ws.path().join("videos/kaisetsu/honpen");
    fs::write(
        main_dir.join("honpen.txt"),
        "---\ntitle: 本編動画\npreset: kaisetsu\n---\n",
    )
    .unwrap();
    fs::write(main_dir.join("honpen.html"), "<html>ok</html>").unwrap();
    fs::write(main_dir.join("honpen.webm"), b"fake-webm-bytes").unwrap();
    let vmeta = fs::metadata(main_dir.join("honpen.webm")).unwrap();
    use std::os::unix::fs::MetadataExt;

    // Path migration record allowing old receipt path to match new folder
    fs::write(
        ws.path().join(".yukkuri-studio/path-migrations.json"),
        json!({ "moves": [{ "from": "videos/naze/honpen", "to": "videos/kaisetsu/honpen" }] })
            .to_string(),
    )
    .unwrap();
    assert_eq!(
        migrated_path(ws.path(), "videos/naze/honpen/honpen.webm").unwrap(),
        "videos/kaisetsu/honpen/honpen.webm"
    );

    fs::write(
        main_dir.join("honpen.youtube.json"),
        json!({
            "videoId": "dQw4w9WgXcQ",
            "file": "videos/naze/honpen/honpen.webm",
            "size": vmeta.len(),
            "mtime": vmeta.mtime(),
        })
        .to_string(),
    )
    .unwrap();

    // Short video referencing main video
    let short_proj = update(ws.path(), |s| {
        create_project(
            ws.path(),
            s,
            "切り抜きショート",
            "",
            "",
            "clip",
            "clip",
            "kaisetsu",
            Some(&json!({ "videoType": "short", "publishMode": "none" })),
        )
    })
    .unwrap();
    let short_id = short_proj["id"].as_str().unwrap();
    let short_dir = ws.path().join("videos/kaisetsu/short/clip");
    fs::write(
        short_dir.join("clip.txt"),
        "---\ntitle: 切り抜きショート\nformat: short\nbase: ../../honpen/honpen.txt#第1章\n---\n",
    )
    .unwrap();

    invalidate_completion(ws.path());
    let state = completion_state(ws.path(), &load(ws.path()).unwrap()).unwrap();
    let main_c = project_of(&state, main_id).unwrap();
    assert_eq!(main_c["completion"]["video"], "created");
    assert_eq!(main_c["completion"]["upload"], "uploaded");
    assert_eq!(main_c["completion"]["url"], "https://youtu.be/dQw4w9WgXcQ");
    let (vl, ul) = completion_labels(main_c);
    assert_eq!(vl, "WebM作成済");
    assert_eq!(ul, "アップロード済");

    let short_c = project_of(&state, short_id).unwrap();
    assert_eq!(short_c["sourceVideo"]["status"], "linked");
    assert_eq!(short_c["sourceVideo"]["projectId"], main_id);
    assert_eq!(short_c["sourceVideo"]["chapter"], "第1章");
    assert_eq!(
        short_c["sourceVideo"]["url"],
        "https://youtu.be/dQw4w9WgXcQ"
    );
}

#[test]
fn playlist_routing_and_thumbnails() {
    let ws = TempWorkspace::new();
    init(ws.path(), None).unwrap();

    fs::write(
        ws.path().join(".yukkuri-studio/playlist-routing.json"),
        json!({
            "version": 1,
            "bySeries": {
                "kaisetsu": {
                    "normal": { "id": "PL_KAISETSU_1", "title": "解説まとめ", "channelId": "UC1" }
                }
            }
        })
        .to_string(),
    )
    .unwrap();

    let routing = read_playlist_routing(ws.path()).unwrap().unwrap();
    let mut proj = json!({ "series": "kaisetsu", "videoType": "normal" });
    apply_playlist_routing(&mut proj, Some(&routing));
    assert_eq!(proj["youtubePlaylistSource"], "series-default");
    assert_eq!(proj["youtubePlaylists"][0]["id"], "PL_KAISETSU_1");

    // Explicit target is preserved
    proj["youtubePlaylistSource"] = json!("explicit");
    proj["youtubePlaylists"] =
        json!([{ "id": "PL_CUSTOM", "title": "カスタム", "channelId": "UC1" }]);
    apply_playlist_routing(&mut proj, Some(&routing));
    assert_eq!(proj["youtubePlaylists"][0]["id"], "PL_CUSTOM");

    // Local PNG thumbnail detection and read
    let p = update(ws.path(), |s| {
        create_project(
            ws.path(),
            s,
            "サムネ検証",
            "",
            "",
            "thumb",
            "thumb-test",
            "kaisetsu",
            None,
        )
    })
    .unwrap();
    let png_bytes = [137u8, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13];
    assert_eq!(detect_mime(&png_bytes).unwrap(), "image/png");
    let thumb_path = ws
        .path()
        .join("videos/kaisetsu/thumb-test/thumb.thumbnail.png");
    fs::write(&thumb_path, &png_bytes).unwrap();
    let desc = thumbnail_descriptor(ws.path(), &p).unwrap();
    assert_eq!(desc.source, "local");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let read_res = rt
        .block_on(read_thumbnail(ws.path(), &p, &desc.id))
        .unwrap();
    assert_eq!(read_res.mime, "image/png");
    assert_eq!(read_res.data, png_bytes);
    assert!(
        rt.block_on(read_thumbnail(ws.path(), &p, "wrong-id"))
            .is_err()
    );
}

#[test]
fn operation_state_and_notifications() {
    let busy_job = json!({ "job": { "status": "working" } });
    assert!(!operation_block(&busy_job, &[]).is_empty());

    let idle_proj = json!({
        "assignment": { "status": "submitted", "tabId": "t1", "paneId": "p1" },
        "lastInstruction": { "status": "sent", "at": "2026-10-10T00:00:00Z" }
    });
    let working_workers = vec![WorkerInfo {
        id: "p1".into(),
        tab_id: "t1".into(),
        tab_label: None,
        label: None,
        agent: Some("codex".into()),
        state: "working".into(),
        observed_at: Some(yukkuri_studio::parse_iso_ms("2026-10-10T00:01:00Z").unwrap()),
    }];
    assert!(operation_block(&idle_proj, &working_workers).contains("作業中"));

    let idle_workers = vec![WorkerInfo {
        state: "idle".into(),
        ..working_workers[0].clone()
    }];
    assert_eq!(operation_block(&idle_proj, &idle_workers), "");

    // Notification
    let ws = TempWorkspace::new();
    let root_str = ws.path().to_string_lossy().into_owned();
    let proj = json!({
        "id": "p1",
        "title": "テスト動画",
        "assignment": { "name": "studio-video-1", "paneId": "pane1", "tabId": "tab1", "kind": "codex", "status": "submitted" }
    });
    let src = PaneScope {
        id: "src".into(),
        tab_id: "tab1".into(),
        project_dir: root_str.clone(),
        is_virtual: false,
    };
    let avail = vec![PaneScope {
        id: "pane1".into(),
        tab_id: "tab1".into(),
        project_dir: root_str,
        is_virtual: false,
    }];
    let res = send_notification_with(
        ws.path(),
        &proj,
        Some(&src),
        &avail,
        "stage updated",
        Some("http://127.0.0.1:4199"),
        |args| {
            if args[1] == "get" {
                Ok(json!({
                    "agent": { "paneId": "pane1", "tabId": "tab1", "kind": "codex", "name": "studio-video-1", "instanceId": "inst-1" }
                })
                .to_string())
            } else {
                Ok(json!({ "ok": true }).to_string())
            }
        },
    );
    assert_eq!(res["status"], "sent");
}

#[test]
fn requests_plan_dispatch_finish_instructions_and_sessions() {
    let ws = TempWorkspace::new();
    init(ws.path(), None).unwrap();
    let root_str = ws.path().to_string_lossy().into_owned();

    assert_eq!(worker_capacity(10 * 1024 * 1024 * 1024, 0, 2).unwrap(), 2);
    assert_eq!(worker_capacity(0, 0, 4).unwrap(), 1);
    assert_eq!(worker_capacity(0, 1, 4).unwrap(), 0);

    let req = submit_request(ws.path(), "解説を1本作って", "codex", None).unwrap();
    let rid = req["id"].as_str().unwrap();

    let planned = register_plan(
        ws.path(),
        rid,
        &json!([{
            "title": "宇宙の謎",
            "theme": "初心者向け",
            "videoName": "uchu-no-nazo",
            "series": "kaisetsu",
            "tabLabel": "宇宙の謎"
        }]),
    )
    .unwrap();
    assert_eq!(planned.len(), 1);
    let pid = planned[0]["id"].as_str().unwrap();

    // Idempotent plan replay returns same project
    let replay = register_plan(
        ws.path(),
        rid,
        &json!([{
            "title": "宇宙の謎",
            "theme": "初心者向け",
            "videoName": "uchu-no-nazo",
            "series": "kaisetsu",
            "tabLabel": "宇宙の謎"
        }]),
    )
    .unwrap();
    assert_eq!(replay[0]["id"], pid);

    let sup_sid = Uuid::new_v4().to_string();
    let worker_sid = Uuid::new_v4().to_string();
    let soda = MockSoda::new({
        let root_str = root_str.clone();
        let sup_sid = sup_sid.clone();
        let worker_sid = worker_sid.clone();
        let worker_name = format!("studio-video-{}", &pid[..8]);
        move |args| match args {
            ["snapshot"] => Ok(json!({
                "workspaces": [{ "id": "ws1", "projectDir": root_str }],
                "tabs": [
                    { "id": "tab-studio", "workspaceId": "ws1", "plugin": { "display": "yukkuri-studio" } },
                    { "id": "tab-worker", "workspaceId": "ws1" }
                ],
                "panes": [
                    { "id": "pane-sup", "tabId": "tab-studio", "virtual": false, "status": "running", "agent": { "instanceId": "inst-sup", "kind": "codex", "name": "studio-main-1", "state": "idle" }, "agentSession": { "kind": "codex", "sessionId": sup_sid, "reportedAt": 1700000000000i64 } },
                    { "id": "pane-worker", "tabId": "tab-worker", "virtual": false, "status": "running", "agent": { "instanceId": "inst-w1", "kind": "codex", "name": worker_name, "state": "idle" }, "agentSession": { "kind": "codex", "sessionId": worker_sid, "reportedAt": 1700000000000i64 } }
                ]
            })),
            ["agent", "get", "pane-sup"] | ["agent", "get", "studio-main-1"] => Ok(json!({
                "agent": { "paneId": "pane-sup", "tabId": "tab-studio", "kind": "codex", "name": "studio-main-1", "instanceId": "inst-sup", "state": "idle" }
            })),
            ["tab", "create", ..] => Ok(json!({
                "tab": { "id": "tab-worker", "workspaceId": "ws1" },
                "pane": { "id": "pane-worker", "tabId": "tab-worker", "virtual": false }
            })),
            ["agent", "start", ..]
            | ["agent", "prompt", ..]
            | ["graph", "link", ..]
            | ["pane", "close", ..] => Ok(json!({ "ok": true })),
            ["agent", "get", name] if *name == worker_name => Ok(json!({
                "agent": { "paneId": "pane-worker", "tabId": "tab-worker", "kind": "codex", "name": worker_name, "instanceId": "inst-w1", "state": "idle" }
            })),
            ["pane", "split", ..] => Ok(json!({
                "pane": { "id": "pane-sup-2", "tabId": "tab-studio", "virtual": false }
            })),
            other => Err(yukkuri_studio::StudioError::new(format!(
                "unexpected soda call: {other:?}"
            ))),
        }
    });

    let sup = bind_supervisor(ws.path(), "ws1", "pane-sup", &soda).unwrap();
    assert_eq!(sup["status"], "ready");

    let mem = || 16u64 * 1024 * 1024 * 1024;
    orchestration_tick(ws.path(), "ws1", Some(&soda), Some(&mem), false).unwrap();

    let state = load(ws.path()).unwrap();
    let p = project_of(&state, pid).unwrap();
    assert_eq!(p["assignment"]["status"], "submitted");
    assert_eq!(p["agentSession"]["sessionId"], worker_sid);

    // Post instruction to active idle worker
    let instr_id = Uuid::new_v4().to_string();
    let receipt = post_instruction(
        ws.path(),
        "ws1".into(),
        pid,
        "字幕を少し大きくしてください",
        &instr_id,
        PostInstructionOptions::new(&soda),
    )
    .unwrap();
    assert_eq!(receipt["status"], "sent");
    assert_eq!(instruction_history(ws.path(), pid).unwrap().len(), 1);

    // Confirm instruction finished
    let confirmed = confirm_instruction_finished(ws.path(), pid, &instr_id, "yes", &soda).unwrap();
    assert_eq!(confirmed["status"], "resolved");

    // Finish project completes request too
    let finished = finish_project(ws.path(), pid, "完了しました").unwrap();
    assert_eq!(finished["assignment"]["status"], "completed");
    let st_after = load(ws.path()).unwrap();
    assert_eq!(st_after["requests"][0]["status"], "completed");

    // End session & register session
    let ended = end_session(ws.path(), "ws1", pid, &soda).unwrap();
    assert_eq!(ended["status"], "stopped");
    let custom_sid = Uuid::new_v4().to_string();
    let reg = register_session(ws.path(), pid, &custom_sid).unwrap();
    assert_eq!(reg["agentSession"]["sessionId"], custom_sid);

    // Unused imports sanity check
    let _ = (
        capture_sessions,
        confirm_worker,
        queue_project,
        resume_session,
        retry_request,
        start_supervisor,
        submit_normal_request,
        soda.recorded().len(),
    );
}

#[test]
fn production_controls_html_review_and_manual_delivery() {
    let ws = TempWorkspace::new();
    init(ws.path(), None).unwrap();
    let root_str = ws.path().to_string_lossy().into_owned();

    let p = update(ws.path(), |s| {
        create_project(
            ws.path(),
            s,
            "録画テスト",
            "",
            "",
            "rec",
            "rec-test",
            "kaisetsu",
            None,
        )
    })
    .unwrap();
    let pid = p["id"].as_str().unwrap();
    let html_path = ws.path().join("videos/kaisetsu/rec-test/rec.html");
    fs::write(&html_path, "<html>v1</html>").unwrap();

    let rev = record_html_review(ws.path(), pid, "approved", "OK!").unwrap();
    assert_eq!(rev["status"], "approved");
    let ident = html_identity(ws.path(), &p).unwrap();
    assert!(same_html(Some(&rev["artifact"]), Some(&ident)));

    // Set up supervisor for delegation
    update(ws.path(), |s| {
        s.as_object_mut().unwrap().insert(
            "supervisor".to_owned(),
            json!({
                "paneId": "p-sup",
                "tabId": "t-sup",
                "workspaceId": "ws1",
                "kind": "codex",
                "name": "studio-main-1",
                "instanceId": "i-sup",
                "status": "ready"
            }),
        );
        Ok(())
    })
    .unwrap();

    let soda = MockSoda::new(move |args| match args {
        ["snapshot"] => Ok(json!({
            "workspaces": [{ "id": "ws1", "projectDir": root_str }],
            "tabs": [{ "id": "t-sup", "workspaceId": "ws1" }],
            "panes": [{
                "id": "p-sup",
                "tabId": "t-sup",
                "virtual": false,
                "agent": { "instanceId": "i-sup", "kind": "codex", "name": "studio-main-1", "state": "idle" }
            }]
        })),
        ["agent", "get", "studio-main-1"] => Ok(json!({
            "agent": { "paneId": "p-sup", "tabId": "t-sup", "kind": "codex", "name": "studio-main-1", "instanceId": "i-sup", "state": "idle" }
        })),
        ["agent", "prompt", ..] => Ok(json!({ "ok": true })),
        other => Err(yukkuri_studio::StudioError::new(format!("{other:?}"))),
    });

    let req_id = Uuid::new_v4().to_string();
    let res = request_manual_delivery(
        ws.path(),
        "ws1",
        pid,
        "record",
        &json!({}),
        &req_id,
        PostInstructionOptions::new(&soda),
    )
    .unwrap();
    assert_eq!(res["status"], "delegated");
    let st = load(ws.path()).unwrap();
    assert_eq!(
        project_of(&st, pid).unwrap()["manualDelivery"]["action"],
        "record"
    );
}

#[test]
fn audit_preset_and_complete_index_with_ui() {
    let ws = TempWorkspace::new();
    init(ws.path(), None).unwrap();

    let p = update(ws.path(), |s| {
        create_project(
            ws.path(),
            s,
            "監査テスト",
            "",
            "",
            "aud",
            "aud-test",
            "kaisetsu",
            None,
        )
    })
    .unwrap();
    let pid = p["id"].as_str().unwrap();
    let html_rel = "videos/kaisetsu/aud-test/aud.html";
    let html_path = ws.path().join(html_rel);
    fs::write(&html_path, "<html>audit</html>").unwrap();
    let html_sha = audit_hash(ws.path(), html_rel).unwrap();

    let audit_dir = ws.path().join(AUDIT_DIRECTORY);
    fs::create_dir_all(&audit_dir).unwrap();
    fs::write(audit_dir.join("REPORT.md"), "# Report\n").unwrap();
    fs::write(audit_dir.join("findings.csv"), "id\n").unwrap();
    fs::write(
        audit_dir.join("inventory.json"),
        json!({
            "period_end": "2026-10-23T00:00:00Z",
            "rows": [{
                "id": pid,
                "title": "監査テスト",
                "series": "kaisetsu",
                "video_type": "normal",
                "html": html_rel,
                "html_sha256": html_sha,
                "preset": "kaisetsu",
                "expected_by_series": "kaisetsu",
                "findings": []
            }]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        audit_dir.join("assessment.json"),
        json!({
            "period_end": "2026-10-23T00:00:00Z",
            "confirmed_issues": [],
            "followup_differences": [],
            "historical_rule_differences": [],
            "excluded_exceptions": []
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        audit_dir.join("short-visual-review.json"),
        json!({ "reviewed_at": "2026-10-23T00:00:00Z", "videos": [] }).to_string(),
    )
    .unwrap();
    fs::write(
        audit_dir.join("normal-visual-spotcheck.json"),
        json!({ "reviewed_at": "2026-10-23T00:00:00Z", "videos": [] }).to_string(),
    )
    .unwrap();

    let audit = load_audit(ws.path(), &p);
    assert_eq!(audit["status"], "loaded");
    assert_eq!(audit["freshness"], "current");

    let ev = audit_evidence(ws.path(), &p, "0").unwrap();
    assert_eq!(ev.kind, "text");
    assert!(audit_evidence(ws.path(), &p, "999").is_err());

    let mut p_with_audit = p.clone();
    p_with_audit
        .as_object_mut()
        .unwrap()
        .insert("audit".to_owned(), audit);
    let html = audit_ui(&p_with_audit);
    assert!(html.contains("監査項目と監査結果"));
    assert!(html.contains("現在のHTMLとSHA一致"));
}

#[test]
fn youtube_feedback_comments_drafts_replies_and_playlists() {
    let ws = TempWorkspace::new();
    init(ws.path(), None).unwrap();

    let p = update(ws.path(), |s| {
        create_project(
            ws.path(),
            s,
            "YT連携テスト",
            "",
            "",
            "yt",
            "yt-test",
            "kaisetsu",
            None,
        )
    })
    .unwrap();
    let pid = p["id"].as_str().unwrap();
    let vdir = ws.path().join("videos/kaisetsu/yt-test");
    fs::write(vdir.join("yt.webm"), b"webm").unwrap();
    let st = fs::metadata(vdir.join("yt.webm")).unwrap();
    use std::os::unix::fs::MetadataExt;
    fs::write(
        vdir.join("yt.youtube.json"),
        json!({
            "videoId": "abcDEF12345",
            "file": "videos/kaisetsu/yt-test/yt.webm",
            "size": st.len(),
            "mtime": st.mtime()
        })
        .to_string(),
    )
    .unwrap();

    let comment_obj = json!({
        "id": "c1",
        "text": "なぜ青いのですか？",
        "author": "視聴者A",
        "authorChannelId": "UCviewer",
        "publishedAt": "2026-10-20T00:00:00Z",
        "updatedAt": "2026-10-20T00:00:00Z",
        "likeCount": 3,
        "replyCount": 0,
        "replies": []
    });
    assert!(reply_suggestion(&comment_obj).contains("ご質問"));

    let api = MockYoutube::new(vec![
        Ok(json!({
            "videoId": "abcDEF12345",
            "title": "YT連携テスト",
            "channelId": "UCmine",
            "owner": true,
            "canReply": true,
            "statistics": { "viewCount": "1234", "likeCount": "56", "commentCount": "1" },
            "comments": [comment_obj.clone()],
            "nextPageToken": ""
        })),
        Ok(json!({
            "videoId": "abcDEF12345",
            "commentId": "c1",
            "channelId": "UCmine",
            "reply": {
                "id": "r1",
                "parentId": "c1",
                "text": "レイリー散乱によるものです！",
                "author": "自分",
                "authorChannelId": "UCmine",
                "publishedAt": "2026-10-20T01:00:00Z",
                "updatedAt": "2026-10-20T01:00:00Z"
            }
        })),
        Ok(json!({
            "videoId": "abcDEF12345",
            "commentId": "c1",
            "replies": [{
                "id": "r1",
                "parentId": "c1",
                "text": "レイリー散乱によるものです！",
                "author": "自分",
                "authorChannelId": "UCmine",
                "publishedAt": "2026-10-20T01:00:00Z",
                "updatedAt": "2026-10-20T01:00:00Z"
            }],
            "repliesPartial": false
        })),
        Ok(json!({
            "playlists": [{ "id": "PL1", "title": "解説シリーズ", "channelId": "UCmine", "itemCount": 1 }],
            "partial": false
        })),
        Ok(json!({
            "playlistId": "PL1",
            "itemCount": 1,
            "items": [{ "id": "pi1", "videoId": "abcDEF12345", "title": "YT連携テスト", "position": 0 }],
            "nextPageToken": ""
        })),
        Ok(json!({
            "videoId": "abcDEF12345",
            "playlists": [{ "id": "PL1", "title": "解説シリーズ", "channelId": "UCmine", "membership": "absent", "itemId": "" }],
            "partial": false
        })),
        Ok(json!({
            "videoId": "abcDEF12345",
            "playlistId": "PL1",
            "itemId": "pi-new",
            "alreadyPresent": false
        })),
        Ok(json!({
            "videoId": "abcDEF12345",
            "playlistIds": ["PL1"],
            "changes": []
        })),
        Ok(json!({
            "playlists": [{ "id": "PL1", "title": "解説シリーズ", "channelId": "UCmine" }],
            "videos": [{
                "videoId": "abcDEF12345",
                "available": true,
                "title": "YT連携テスト",
                "channelId": "UCmine",
                "statistics": { "viewCount": "1500" },
                "memberships": [{ "id": "PL1", "title": "解説シリーズ", "channelId": "UCmine", "membership": "member" }]
            }],
            "partial": false
        })),
    ]);

    refresh_youtube(ws.path(), pid, &json!({}), &api).unwrap();

    // Template draft cannot be sent directly
    let tmpl = save_youtube_draft(
        ws.path(),
        pid,
        &json!({ "expectedVideoId": "abcDEF12345", "commentId": "c1" }),
        true,
        "human",
    )
    .unwrap();
    assert_eq!(tmpl["source"], "template");
    assert!(
        send_youtube_reply(
            ws.path(),
            pid,
            &json!({ "expectedVideoId": "abcDEF12345", "commentId": "c1", "draftHash": tmpl["hash"] }),
            &api,
        )
        .is_err()
    );

    // Human-edited draft can be sent
    let human_draft = save_youtube_draft(
        ws.path(),
        pid,
        &json!({
            "expectedVideoId": "abcDEF12345",
            "commentId": "c1",
            "parentHash": parent_hash(&comment_obj),
            "text": "レイリー散乱によるものです！"
        }),
        false,
        "human",
    )
    .unwrap();
    let sent = send_youtube_reply(
        ws.path(),
        pid,
        &json!({ "expectedVideoId": "abcDEF12345", "commentId": "c1", "draftHash": human_draft["hash"] }),
        &api,
    )
    .unwrap();
    assert_eq!(sent["status"], "sent");
    assert_eq!(sent["replyId"], "r1");

    load_youtube_replies(
        ws.path(),
        pid,
        &json!({ "expectedVideoId": "abcDEF12345", "commentId": "c1" }),
        &api,
    )
    .unwrap();

    refresh_playlists(ws.path(), &api).unwrap();
    fetch_playlist_items(ws.path(), &json!({ "playlistId": "PL1" }), &api).unwrap();
    refresh_memberships(
        ws.path(),
        pid,
        &json!({ "expectedVideoId": "abcDEF12345" }),
        &api,
    )
    .unwrap();
    add_to_playlist(
        ws.path(),
        pid,
        &json!({ "expectedVideoId": "abcDEF12345", "playlistId": "PL1" }),
        &api,
    )
    .unwrap();

    let comp_state = completion_state(ws.path(), &load(ws.path()).unwrap()).unwrap();
    let yt_v = youtube_view(ws.path(), project_of(&comp_state, pid).unwrap());
    let tok = membership_token(yt_v.get("memberships"));
    assert!(!tok.is_empty());
    change_memberships(
        ws.path(),
        pid,
        &json!({
            "expectedVideoId": "abcDEF12345",
            "membershipHash": tok,
            "playlistIds": ["PL1"]
        }),
        &api,
    )
    .unwrap();

    let sum_res = refresh_youtube_summaries(ws.path(), &[pid.to_owned()], &api).unwrap();
    assert_eq!(sum_res["updated"], 1);

    let targets =
        save_playlist_targets(ws.path(), pid, &json!({ "playlistIds": ["PL1"] })).unwrap();
    assert_eq!(targets[0]["id"], "PL1");
    let st_now = completion_state(ws.path(), &load(ws.path()).unwrap()).unwrap();
    let p_now = project_of(&st_now, pid).unwrap();
    assert!(playlist_posting_instruction(ws.path(), p_now).contains("PL1"));

    let lists = playlist_view(ws.path()).unwrap();
    let mut p_ui = p_now.clone();
    p_ui.as_object_mut()
        .unwrap()
        .insert("youtube".to_owned(), youtube_view(ws.path(), p_now));
    assert_eq!(
        playlist_membership_text(p_ui.get("youtube")),
        "解説シリーズ"
    );
    let yhtml = youtube_ui(&p_ui, &lists, 1, true);
    assert!(yhtml.contains("レイリー散乱によるものです！"));
    let mut st_ui = st_now.clone();
    st_ui
        .as_object_mut()
        .unwrap()
        .insert("youtubePlaylists".to_owned(), lists);
    let phtml = playlists_ui(&st_ui, Some("PL1"));
    assert!(phtml.contains("解説シリーズ"));
}

#[test]
fn ui_screens_band_preview_and_cli() {
    let ws = TempWorkspace::new();
    let root_str = ws.path().to_string_lossy().into_owned();

    let init_res = main_cli(&["init".into(), "--workspace".into(), root_str.clone()]).unwrap();
    assert_eq!(init_res["next"], "sodactl ext reload");

    let created = main_cli(&[
        "create".into(),
        "--workspace".into(),
        root_str.clone(),
        "--title".into(),
        "CLI制作テスト".into(),
        "--video-name".into(),
        "cli-test".into(),
        "--series".into(),
        "10sen".into(),
    ])
    .unwrap();
    let pid = created["id"].as_str().unwrap().to_owned();

    main_cli(&[
        "stage".into(),
        "--workspace".into(),
        root_str.clone(),
        "--project".into(),
        pid.clone(),
        "--stage".into(),
        "brief".into(),
        "--status".into(),
        "done".into(),
        "--note".into(),
        "企画完了".into(),
    ])
    .unwrap();

    let state = main_cli(&["list".into(), "--workspace".into(), root_str]).unwrap();
    let kinds = vec![AgentKind {
        kind: "codex".into(),
        label: "Codex".into(),
        available: true,
    }];
    let list_html = library_ui(
        &state,
        None,
        "お知らせ",
        &[],
        &kinds,
        true,
        None,
        &RenderContext::default(),
    );
    assert!(list_html.contains("CLI制作テスト"));
    assert!(list_html.contains("artifact-popup"));

    let detail_html = library_ui(
        &state,
        Some(&pid),
        "",
        &[],
        &kinds,
        true,
        None,
        &RenderContext {
            detail_tab: Some("review".into()),
            ..Default::default()
        },
    );
    assert!(detail_html.contains("data-detail-project"));
    assert!(detail_html.contains("成果物を確認"));

    let band = band_ui(&state, Some(&pid));
    assert!(band.contains("1/9 工程完了"));
    assert!(preview_popup().contains("soda.action('view-ready')"));

    let _ = (artifact_name, set_project_folder, sha256_hex);
}
