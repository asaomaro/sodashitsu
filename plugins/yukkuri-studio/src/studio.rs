use crate::import::import_productions;
use crate::model::{
    create_project, init, load, project_of, project_of_mut, set_project_folder, set_stage, update,
};
use crate::requests::{
    SodaRunner, SodactlRunner, bind_supervisor, finish_project, orchestration_tick, read_plan_file,
    register_plan, submit_request,
};
use crate::sessions::capture_sessions;
use crate::youtube_feedback::save_youtube_draft;
use crate::{Result, StudioError, is_within_dir, resolve_path};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub const CLI_COMMANDS: &[&str] = &[
    "init",
    "list",
    "import",
    "create",
    "folder",
    "stage",
    "request",
    "plan",
    "finish",
    "supervisor",
    "dispatch",
    "youtube-draft",
];

pub fn is_cli_command(arg: &str) -> bool {
    CLI_COMMANDS.contains(&arg)
}

pub fn main_cli(argv: &[String]) -> Result<Value> {
    let command = argv.first().map(String::as_str).unwrap_or("");
    let args = if argv.len() > 1 { &argv[1..] } else { &[] };
    let mut opts: HashMap<String, String> = HashMap::new();
    let mut i = 0;
    while i < args.len() {
        let flag = &args[i];
        if !flag.starts_with("--") || i + 1 >= args.len() {
            return Err(StudioError::new("オプションには値が必要です"));
        }
        opts.insert(flag[2..].to_owned(), args[i + 1].clone());
        i += 2;
    }

    let cwd = std::env::current_dir()?;
    let root = match opts.get("workspace") {
        Some(w) => resolve_path(&cwd, w),
        None => cwd,
    };

    let opt = |k: &str| opts.get(k).map(String::as_str);

    match command {
        "youtube-draft" => {
            let file_in = opt("file").unwrap_or("");
            let file = fs::canonicalize(resolve_path(&root, file_in))?;
            let base = fs::canonicalize(&root)?;
            let st = fs::symlink_metadata(&file)?;
            if !is_within_dir(&base, &file) || !st.is_file() || st.len() > 20_000 {
                return Err(StudioError::new(
                    "返信案はPJ内のUTF-8ファイル（20KB以内）を指定してください",
                ));
            }
            let text = fs::read_to_string(&file)?;
            save_youtube_draft(
                &root,
                opt("project").unwrap_or(""),
                &json!({
                    "expectedVideoId": opt("video-id"),
                    "commentId": opt("comment-id"),
                    "parentHash": opt("parent-hash"),
                    "text": text,
                }),
                false,
                "assistant",
            )
        }
        "request" => {
            let delivery = if opt("video-type").is_some() || opt("publish-mode").is_some() {
                Some(json!({
                    "videoType": opt("video-type").unwrap_or("normal"),
                    "publishMode": opt("publish-mode").unwrap_or("none"),
                    "publishAt": opt("publish-at"),
                }))
            } else {
                None
            };
            submit_request(
                &root,
                opt("text").unwrap_or(""),
                opt("kind").unwrap_or("codex"),
                delivery.as_ref(),
            )
        }
        "plan" => {
            let plan = read_plan_file(&PathBuf::from(opt("file").unwrap_or("")))?;
            let projects = register_plan(&root, opt("request").unwrap_or(""), &plan)?;
            Ok(Value::Array(projects))
        }
        "finish" => {
            let pid = opt("project").unwrap_or("");
            if std::env::var("SODA_SERVER_URL").is_ok_and(|u| !u.is_empty())
                && let Ok(state) = load(&root)
                && let Ok(p) = project_of(&state, pid)
                && let Some(ws_id) = p
                    .get("assignment")
                    .and_then(|a| a.get("workspaceId"))
                    .and_then(Value::as_str)
            {
                if let Ok(soda) = SodactlRunner::new(&root)
                    && let Ok(snap) = soda.run(&["snapshot"])
                    && let Err(e) = capture_sessions(&root, &snap, ws_id)
                {
                    eprintln!("会話IDの更新を確認できません: {}", e.message);
                }
            }
            finish_project(&root, pid, opt("note").unwrap_or(""))
        }
        "supervisor" => {
            let soda = SodactlRunner::new(&root)?;
            bind_supervisor(
                &root,
                opt("workspace-id").unwrap_or(""),
                opt("pane").unwrap_or(""),
                &soda,
            )
        }
        "dispatch" => {
            orchestration_tick(&root, opt("workspace-id").unwrap_or(""), None, None, false)?;
            Ok(Value::Null)
        }
        "init" => {
            let ws = init(&root, opt("skill-dir"))?;
            Ok(json!({
                "workspace": ws.to_string_lossy().as_ref(),
                "next": "sodactl ext reload",
            }))
        }
        "import" => import_productions(&root),
        "list" => load(&root),
        "create" => {
            let delivery = if opt("video-type").is_some() || opt("publish-mode").is_some() {
                Some(json!({
                    "videoType": opt("video-type").unwrap_or("normal"),
                    "publishMode": opt("publish-mode").unwrap_or("none"),
                    "publishAt": opt("publish-at"),
                }))
            } else {
                None
            };
            update(&root, |s| {
                create_project(
                    &root,
                    s,
                    opt("title").unwrap_or(""),
                    opt("theme").unwrap_or(""),
                    opt("folder").unwrap_or(""),
                    opt("prefix").unwrap_or("video"),
                    opt("video-name").unwrap_or(""),
                    opt("series").unwrap_or("kaisetsu"),
                    delivery.as_ref(),
                )
            })
        }
        "folder" => {
            let pid = opt("project").unwrap_or("");
            let folder = opt("folder").unwrap_or("");
            let prefix = opt("prefix").unwrap_or("video");
            update(&root, |s| {
                let p = project_of_mut(s, pid)?;
                set_project_folder(&root, p, folder, prefix)?;
                Ok(p.clone())
            })
        }
        "stage" => {
            let pid = opt("project").unwrap_or("");
            let stage = opt("stage").unwrap_or("");
            let status = opt("status").unwrap_or("");
            let note = opt("note").unwrap_or("");
            update(&root, |s| {
                let p = project_of_mut(s, pid)?;
                set_stage(p, stage, status, note)?;
                Ok(p.clone())
            })
        }
        _ => Err(StudioError::new(
            "soda-plugin-yukkuri-studio init|list|import|create|folder|stage|request|plan|finish|supervisor|dispatch|youtube-draft --workspace <dir> [--skill-dir <dir>] [--title <text> --video-name <romaji>] [--project <UUID> --stage <stage> --status <status>]",
        )),
    }
}
