//! Current entry: main display sdk-task or non-band view; requires_project:true,
//! allow:["agent-start"]. Static controls never send input to an existing PTY.
use serde_json::{Value, json};
use sodashitsu_extension_sdk::{
    CallOptions, Client, Options, Session,
    codec::Event,
    task::{Id, Kind, Kinds, Prepare, RelativePath, Status, Target, TaskRef},
};
use std::{
    collections::{BTreeMap, VecDeque},
    future::Future,
    pin::Pin,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TEMPLATE: &str = include_str!("../../../packages/extension-sdk/examples/task.html");
const METHODS: [&str; 5] = [
    "task.kinds",
    "task.prepare",
    "task.start",
    "task.status",
    "task.cancel",
];
struct Face {
    pane: String,
    instance: Id,
    name: String,
    project: String,
    generation: u64,
    current: Option<(Value, Value)>,
    kind: Option<Kind>,
    file: String,
    task: Option<Status>,
    attempted: bool,
    cancel_requested: bool,
    cancel_awaiting: bool,
    unavailable: bool,
    notice: String,
    kinds: Option<Kinds>,
    kinds_attempted: bool,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    Kinds,
    Prepare,
    Start,
    Cancel,
    Status,
}
enum Output {
    Kinds(Kinds),
    Status(Status),
}
struct WorkError {
    unavailable: bool,
}
fn task_error(error: sodashitsu_extension_sdk::Error) -> WorkError {
    WorkError {
        unavailable: error
            .service()
            .is_some_and(|service| service.code() == "task_not_found"),
    }
}
type WorkResult = std::result::Result<Output, WorkError>;
struct Pending {
    generation: u64,
    operation: Operation,
    future: Pin<Box<dyn Future<Output = WorkResult> + Send>>,
}
struct State {
    face: Option<Face>,
    generation: u64,
    pending: Option<Pending>,
    history: VecDeque<Status>,
    supported: bool,
}
fn label(state: sodashitsu_extension_sdk::task::State) -> &'static str {
    use sodashitsu_extension_sdk::task::State::*;
    match state {
        Preparing => "指示を準備中",
        Ready => "準備完了。内容を確認して開始してください",
        Queued => "受付済み",
        Creating => "作業ペインを作成中",
        Committed => "起動を確定済み",
        Started => "起動指示済み",
        Failed => "失敗",
        Cancelled => "取消済み",
        Unknown => "結果不明",
    }
}
fn escaped(value: &str) -> String {
    value
        .chars()
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            '\'' => "&#39;".into(),
            _ => c.to_string(),
        })
        .collect()
}
fn select(panes: &Value, key: &str) -> Result<Option<(String, Id, String, String)>> {
    for pane in panes.as_array().filter(|p| p.len() <= 64).ok_or("panes")? {
        let id = pane["id"].as_str().ok_or("pane")?;
        Id::parse(id)?;
        let views = pane["views"]
            .as_array()
            .filter(|p| p.len() <= 8)
            .ok_or("views")?;
        let Some(project) = pane["project_dir"].as_str().filter(|p| !p.is_empty()) else {
            continue;
        };
        if pane["content"]["kind"] == "app" && pane["content"]["binding"]["extension_key"] == key {
            return Ok(Some((
                id.into(),
                Id::parse(
                    pane["content"]["binding"]["id"]
                        .as_str()
                        .ok_or("instance")?,
                )?,
                "sdk-task".into(),
                project.into(),
            )));
        }
        for view in views {
            if view["extension_key"] == key
                && !matches!(view["placement"].as_str(), Some("band-top" | "band-bottom"))
            {
                let instance = Id::parse(view["id"].as_str().ok_or("instance")?)?;
                return Ok(Some((
                    id.into(),
                    instance,
                    instance.as_uuid().simple().to_string(),
                    project.into(),
                )));
            }
        }
    }
    Ok(None)
}
impl State {
    fn remember(&mut self, task: Status) {
        if let Some(index) = self
            .history
            .iter()
            .position(|v| v.task_id() == task.task_id())
        {
            self.history.remove(index);
        }
        self.history.push_back(task);
        while self.history.len() > 8 {
            self.history.pop_front();
        }
    }
    fn adopt(&mut self, panes: &Value, key: &str) -> Result<bool> {
        let selected = select(panes, key)?;
        if let (Some(old), Some((pane, instance, name, project))) = (&self.face, &selected)
            && old.pane == *pane
            && old.instance == *instance
            && old.name == *name
            && old.project == *project
        {
            return Ok(false);
        }
        if let Some(old) = self.face.take()
            && let Some(task) = old.task
        {
            self.remember(task);
        }
        self.generation = self.generation.checked_add(1).ok_or("generation")?;
        self.face = selected.map(|(pane, instance, name, project)| Face {
            pane,
            instance,
            name,
            project,
            generation: self.generation,
            current: None,
            kind: None,
            file: String::new(),
            task: None,
            attempted: false,
            cancel_requested: false,
            cancel_awaiting: false,
            unavailable: false,
            notice: String::new(),
            kinds: None,
            kinds_attempted: false,
        });
        Ok(true)
    }
    fn content(&self) -> Result<String> {
        let f = self.face.as_ref().ok_or("face")?;
        let busy = self.pending.is_some();
        let task = f.task.as_ref();
        let available = f
            .kind
            .zip(f.kinds.as_ref())
            .is_some_and(|(kind, kinds)| kinds.available(kind));
        let mut values = BTreeMap::<&str, String>::new();
        values.insert("project", escaped(&f.project));
        values.insert("generation", f.generation.to_string());
        values.insert(
            "kind",
            escaped(f.kind.map(|k| k.name()).unwrap_or("未選択")),
        );
        values.insert("file", escaped(&f.file));
        let message = if !self.supported {
            "この拡張ではタスク起動を利用できません"
        } else if busy {
            "処理中。受付済みの結果を確認しています"
        } else if !f.notice.is_empty() {
            &f.notice
        } else if f.cancel_requested && task.is_some_and(|t| t.cancel_allowed()) {
            if f.cancel_awaiting {
                "取消要求済みです。開始せず、状態を確認してください"
            } else {
                "取消要求済みです。必要なら取消を再要求してください"
            }
        } else if let Some(task) = task {
            label(task.state())
        } else {
            "種類と指示ファイルを選んで準備してください"
        };
        values.insert("message", escaped(message));
        for (key, disabled) in [
            ("inputDisabled", busy || task.is_some() || f.kinds.is_none()),
            (
                "startDisabled",
                busy || task
                    .is_none_or(|t| t.state() != sodashitsu_extension_sdk::task::State::Ready)
                    || f.attempted
                    || f.cancel_requested
                    || f.unavailable
                    || !available,
            ),
            (
                "cancelDisabled",
                busy || task.is_none_or(|t| !t.cancel_allowed())
                    || f.cancel_awaiting
                    || f.unavailable,
            ),
            ("statusDisabled", busy || task.is_none()),
            (
                "newDisabled",
                busy || task.is_none_or(|t| !t.state().terminal() && !f.unavailable),
            ),
            ("kindsDisabled", busy || !self.supported),
        ] {
            values.insert(
                key,
                if disabled {
                    "disabled".into()
                } else {
                    String::new()
                },
            );
        }
        values.insert(
            "taskId",
            task.map(|t| t.task_id().to_string())
                .unwrap_or("未受付".into()),
        );
        values.insert(
            "paneId",
            task.and_then(|t| t.pane_id())
                .map(|id| id.to_string())
                .unwrap_or("未作成".into()),
        );
        values.insert(
            "save",
            task.map(|t| {
                use sodashitsu_extension_sdk::task::SaveEffect::*;
                let text = match t.save_effect() {
                    Replaced => "作業ペインは保存済み",
                    Unknown => "保存結果は不明",
                    None => "作業ペインの保存はありません",
                };
                format!(
                    "{text}{}",
                    if t.cleanup_incomplete() {
                        "。一時資源の回収は不完全です"
                    } else {
                        ""
                    }
                )
            })
            .unwrap_or_default(),
        );
        let mut options = format!(
            "<option value=\"\"{}>選択してください</option>",
            if f.kind.is_none() { " selected" } else { "" }
        );
        for kind in Kind::ALL {
            options.push_str(&format!(
                "<option value=\"{}\"{}{}>{}</option>",
                kind.name(),
                if f.kind == Some(kind) {
                    " selected"
                } else {
                    ""
                },
                if f.kinds.as_ref().is_some_and(|v| v.available(kind)) {
                    ""
                } else {
                    " disabled"
                },
                kind.name()
            ));
        }
        values.insert("options", options);
        values.insert(
            "history",
            self.history
                .iter()
                .map(|t| {
                    format!(
                        "<p><code>{}</code>: {}</p>",
                        t.task_id(),
                        escaped(label(t.state()))
                    )
                })
                .collect(),
        );
        // One pass: replacement data may itself contain literal template markers.
        let mut output = String::new();
        let mut rest = TEMPLATE;
        while let Some(start) = rest.find("{{") {
            output.push_str(&rest[..start]);
            rest = &rest[start + 2..];
            let end = rest.find("}}").ok_or("template")?;
            output.push_str(values.get(&rest[..end]).ok_or("template")?);
            rest = &rest[end + 2..];
        }
        output.push_str(rest);
        Ok(output)
    }
}
async fn rpc(client: &Client, method: &str, params: Value) -> Result<Value> {
    Ok(client
        .call(method, Some(params), CallOptions::default())
        .await?
        .ok_or("reply")?)
}
async fn render(client: &Client, state: &mut State) -> Result<()> {
    if state.face.is_none() {
        return Ok(());
    }
    let content = state.content()?;
    let f = state.face.as_mut().unwrap();
    f.current = None;
    match rpc(client,"display.set",json!({"paneId":f.pane,"name":f.name,"kind":"panel","format":"html","title":"タスク依頼","content":content})).await{
  Ok(value)=>{Id::parse(value["display"]["id"].as_str().ok_or("display")?)?;Id::parse(value["display"]["version"].as_str().ok_or("version")?)?;f.current=Some((value["display"]["id"].clone(),value["display"]["version"].clone()));},
  Err(_)=>f.notice="表示結果を確認できません。受付済みの依頼は作業ペインで確認してください".into(),
 }
    Ok(())
}
async fn begin(client: &Client, state: &mut State, operation: Operation) -> Result<()> {
    if state.pending.is_some() || !state.supported {
        return Ok(());
    }
    let Some(f) = state.face.as_mut() else {
        return Ok(());
    };
    let reference = f.task.as_ref().map(|t| TaskRef::new(t.task_id()));
    if operation == Operation::Start {
        if f.task
            .as_ref()
            .is_none_or(|t| t.state() != sodashitsu_extension_sdk::task::State::Ready)
            || f.attempted
            || f.cancel_requested
            || f.unavailable
        {
            return Ok(());
        }
        f.attempted = true;
    }
    if operation == Operation::Cancel {
        if f.task.as_ref().is_none_or(|t| !t.cancel_allowed()) || f.cancel_awaiting || f.unavailable
        {
            return Ok(());
        }
        f.cancel_requested = true;
        f.cancel_awaiting = true;
    }
    if operation == Operation::Status && reference.is_none() {
        return Ok(());
    }
    if operation == Operation::Kinds {
        f.kinds_attempted = true;
    }
    let target = Target::new(Id::parse(&f.pane)?, f.instance);
    let kind = f.kind;
    let file = f.file.clone();
    let generation = f.generation;
    let worker = client.clone();
    let future = Box::pin(async move {
        let options = CallOptions::default();
        match operation {
            Operation::Kinds => worker
                .task_kinds(&target, options)
                .await
                .map(Output::Kinds)
                .map_err(task_error),
            Operation::Prepare => {
                let request = Prepare::new(
                    target,
                    kind.ok_or(WorkError { unavailable: false })?,
                    RelativePath::parse(&file).map_err(|_| WorkError { unavailable: false })?,
                );
                worker
                    .task_prepare(&request, options)
                    .await
                    .map(Output::Status)
                    .map_err(task_error)
            }
            Operation::Start => worker
                .task_start(&reference.ok_or(WorkError { unavailable: false })?, options)
                .await
                .map(Output::Status)
                .map_err(task_error),
            Operation::Cancel => worker
                .task_cancel(&reference.ok_or(WorkError { unavailable: false })?, options)
                .await
                .map(Output::Status)
                .map_err(task_error),
            Operation::Status => worker
                .task_status(&reference.ok_or(WorkError { unavailable: false })?, options)
                .await
                .map(Output::Status)
                .map_err(task_error),
        }
    });
    state.pending = Some(Pending {
        generation,
        operation,
        future,
    });
    render(client, state).await
}
async fn drive(client: &Client, state: &mut State) -> Result<()> {
    if state.pending.is_none()
        && state.supported
        && state.face.as_ref().is_some_and(|f| !f.kinds_attempted)
    {
        begin(client, state, Operation::Kinds).await?;
    }
    Ok(())
}
async fn complete(client: &Client, state: &mut State, result: WorkResult) -> Result<()> {
    let job = state.pending.take().ok_or("pending")?;
    let notice = match &result {
        Ok(Output::Status(task))
            if job.operation == Operation::Cancel
                && task.state() != sodashitsu_extension_sdk::task::State::Cancelled =>
        {
            "取消を要求しました。確定済みの起動は取り消されません。状態を確認してください"
        }
        Err(_) if job.operation == Operation::Prepare => {
            "準備結果を確認できません。起動は要求していません"
        }
        Err(_) => "結果を確認できません。依頼IDの状態と作業ペインを確認してください",
        _ => "",
    };
    if let Ok(Output::Status(task)) = &result {
        state.remember(task.clone());
    }
    if let Some(f) = state.face.as_mut()
        && f.generation == job.generation
    {
        f.notice = notice.into();
        match result {
            Ok(Output::Kinds(kinds)) => f.kinds = Some(kinds),
            Ok(Output::Status(task)) => {
                f.task = Some(task);
                f.unavailable = false;
                if job.operation == Operation::Status {
                    f.cancel_awaiting = false;
                }
            }
            Err(error) => {
                if !matches!(job.operation, Operation::Kinds | Operation::Prepare) {
                    f.unavailable = error.unavailable;
                }
            }
        }
    }
    render(client, state).await?;
    drive(client, state).await
}
async fn event(
    client: &Client,
    state: &mut State,
    event: Event,
    key: &str,
    version: &str,
    run: &str,
) -> Result<()> {
    let v = event.value();
    if event.kind() == "ext.panes" {
        if state.adopt(&v["panes"], key)? {
            render(client, state).await?;
            drive(client, state).await?;
        }
        return Ok(());
    }
    if let Some(call) = event.app_call()? {
        let t = call.target();
        let valid = t.run_id().to_string() == run
            && t.extension_key().as_str() == key
            && t.registration_version().to_string() == version
            && call.operation().as_str() == "status"
            && call.params().as_object().is_some_and(|v| v.is_empty())
            && state.face.as_ref().is_some_and(|f| {
                f.instance.as_uuid() == t.instance_id().as_uuid()
                    && f.pane == t.pane_id().to_string()
            });
        let params = if valid {
            json!({"call_id":call.call_id(),"ok":true,"result":{"task":state.face.as_ref().and_then(|f|f.task.as_ref()),"working":state.pending.is_some(),"retained_task_ids":state.history.iter().map(|t|t.task_id()).collect::<Vec<_>>()}})
        } else {
            json!({"call_id":call.call_id(),"ok":false,"error":"現在の対象ではありません"})
        };
        rpc(client, "app.result", params).await?;
        return Ok(());
    }
    if event.kind() != "display.action" || state.pending.is_some() {
        return Ok(());
    }
    let Some(f) = state.face.as_mut() else {
        return Ok(());
    };
    if v["paneId"] != f.pane
        || v["name"] != f.name
        || !f
            .current
            .as_ref()
            .is_some_and(|(id, version)| v["displayId"] == *id && v["version"] == *version)
    {
        return Ok(());
    }
    let Some(data) = v["data"].as_object() else {
        return Ok(());
    };
    let action = v["action"].as_str().unwrap_or("");
    if action == "prepare" {
        let generation = f.generation.to_string();
        if f.task.is_some()
            || data.len() != 3
            || data
                .keys()
                .any(|k| !["generation", "kind", "task_file"].contains(&k.as_str()))
            || data.get("generation").and_then(Value::as_str) != Some(generation.as_str())
        {
            return Ok(());
        }
        let Some(kind) = data["kind"].as_str().and_then(|s| Kind::parse(s).ok()) else {
            return Ok(());
        };
        if !f.kinds.as_ref().is_some_and(|k| k.available(kind)) {
            return Ok(());
        }
        let Some(file) = data["task_file"].as_str() else {
            return Ok(());
        };
        f.kind = Some(kind);
        f.file = file.into();
        return begin(client, state, Operation::Prepare).await;
    }
    if data.len() != 1 || data.get("value") != Some(&json!(f.generation.to_string())) {
        return Ok(());
    }
    match action {
        "reset" if f.task.is_none() => {
            f.kind = None;
            f.file.clear();
            f.notice.clear();
            render(client, state).await?;
        }
        "new"
            if f.task
                .as_ref()
                .is_some_and(|t| t.state().terminal() || f.unavailable) =>
        {
            let old = f.task.take().unwrap();
            f.attempted = false;
            f.cancel_requested = false;
            f.cancel_awaiting = false;
            f.unavailable = false;
            f.notice = "新しい依頼を準備してください。前の依頼は削除されません".into();
            state.remember(old);
            render(client, state).await?;
        }
        "kinds" => begin(client, state, Operation::Kinds).await?,
        "start" => begin(client, state, Operation::Start).await?,
        "cancel" => begin(client, state, Operation::Cancel).await?,
        "status" => begin(client, state, Operation::Status).await?,
        _ => {}
    }
    Ok(())
}
async fn run() -> Result<()> {
    let mut session = Session::stdio(Options::default()).await?;
    let client = session.client();
    let run = session.hello().run_id().to_string();
    let registered=rpc(&client,"app.register",json!({"operations":[{"name":"status","description":"現在のタスク依頼の表示状態","input_schema":{"type":"object","properties":{},"additionalProperties":false}}]})).await?;
    let key = registered["key"].as_str().ok_or("key")?.to_owned();
    let version = registered["version"].as_str().ok_or("version")?.to_owned();
    Id::parse(&version)?;
    let mut state = State {
        face: None,
        generation: 0,
        pending: None,
        history: VecDeque::new(),
        supported: METHODS.iter().all(|m| session.hello().supports(m)),
    };
    let panes = client
        .call("ext.panes", None, CallOptions::default())
        .await?
        .ok_or("panes")?;
    state.adopt(&panes, &key)?;
    render(&client, &mut state).await?;
    drive(&client, &mut state).await?;
    loop {
        enum Wake {
            Event(Option<Event>),
            Done(WorkResult),
        }
        let wake = if let Some(pending) = state.pending.as_mut() {
            tokio::select! {biased;value=session.next_event()=>Wake::Event(value?),value=&mut pending.future=>Wake::Done(value)}
        } else {
            Wake::Event(session.next_event().await?)
        };
        match wake {
            Wake::Event(Some(value)) => {
                event(&client, &mut state, value, &key, &version, &run).await?
            }
            Wake::Event(None) => break,
            Wake::Done(value) => complete(&client, &mut state, value).await?,
        }
    }
    if let Some(pending) = state.pending {
        let _ = pending.future.await;
    }
    if !session.closed().await.transport_closed {
        return Err("incomplete close".into());
    }
    Ok(())
}
#[tokio::main(flavor = "current_thread")]
async fn main() {
    if run().await.is_err() {
        eprintln!("Rust SDK task example failed");
        std::process::exit(1);
    }
}
