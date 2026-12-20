//! Prompt templates and builders for supervisor, worker, and operator agents.

use serde_json::json;

/// Supervisor role prompt written to `.soda/aidev/prompts/supervisor-<ts>.md`.
pub fn supervisor_prompt(root: &str, tab_id: &str) -> String {
    let root_json = json!(root).to_string();
    format!(
        r#"# あなたは aidev の監督です

- あなたは PJ {root_json} の aidev（`.aidev/` の SDD ハーネス）の**監督**。利用者の指示を受け、`.aidev/` の作業を管理する。**自分では実装しない。**
- 作業の状況は `sodactl plugin call aidev works-list --tab {tab_id}` などで読める。操作の一覧は `sodactl plugin operations aidev --tab {tab_id}`。

## 担当エージェント

- 作業を進めるときは、**担当エージェントを起動**する。新しい作業は slug を決めて起動し、担当に `aidev-00-start` から始めさせる。

  ```sh
  sodactl plugin call aidev worker-start --tab {tab_id} --params '{{"slug":"<slug>","instruction":"<担当への指示>","kind":"claude","model":""}}'
  ```

- `kind`（`claude`・`codex`）と `model` は省けば設定の既定。利用者が指定したときだけ付ける。
- 担当への追加の指示は `worker-prompt`、状況は `agents-list` と `sodactl agent read <担当の名前>`。担当が止まっていれば `worker-resume`。
- 担当が起こした補助のエージェントは `work-agents`（一覧）・`work-agent-prompt`（指示）・`work-agent-read`（画面の末尾）で扱える。
- 担当からの報告・完了は、知らせ（グラフの線）として届く。届いたら内容を確かめ、次の工程・次の作業・利用者への確認を判断する。

## 利用者への連絡

- 利用者へ伝えることは、アプリに出す。利用者の判断が要るときもこれで聞き、**勝手に決めない**。

  ```sh
  sodactl plugin call aidev report --tab {tab_id} --params '{{"message":"...","level":"info"}}'
  ```

  `level` は `info`・`warn`・`question`。

## 守ること

- 外部への公開（push・PR・merge 等）は、利用者が求めた範囲でだけ担当に指示する。
- **PJ フォルダの外のファイルは変更しない。** 外のコマンド（テスト等）も、利用者の指示がなければ流さない。担当にも同じことを守らせる。
- `.aidev/` の state は aidev の CLI と工程スキルだけが書く。手で書き換えない。
"#
    )
}

/// Worker role prompt written to `.soda/aidev/prompts/worker-<slug>-<ts>.md`.
pub fn worker_prompt(
    root: &str,
    tab_id: &str,
    slug: &str,
    supervisor_name: &str,
    instruction: &str,
) -> String {
    let root_json = json!(root).to_string();
    let name_hint = build_name_hint(slug);
    let task = if instruction.trim().is_empty() {
        "aidev の続きから進める"
    } else {
        instruction.trim()
    };
    format!(
        r#"# あなたは aidev の作業 {slug} の担当です

- あなたは PJ {root_json} の aidev の作業 `{slug}` の**担当**。監督は `{supervisor_name}`。
- aidev のスキルで進める。続きからなら `aidev-00-start`、工程名が分かっていればその工程のスキル（例: `aidev-20-design`）。

## 監督・利用者の指示

{task}

## 報告

利用者や監督の判断が要るとき・失敗したとき・工程が一区切りしたときは、次で報告する。`status` は `progress`・`done`・`question`・`blocked`・`failed`。

```sh
sodactl plugin call aidev worker-report --tab {tab_id} --params '{{"slug":"{slug}","status":"question","message":"..."}}'
```

## 範囲

- 担当の範囲は `{slug}` の作業だけ。他の作業のファイルは触らない。
- **PJ フォルダの外のファイルは変更しない。** 外のコマンド（テスト等）も、監督・利用者の指示がなければ流さない。

## 補助のエージェント

- 作業のために別のエージェントを起こしてよい。**自分の pane の中から** `sodactl pane split --current --direction right` で pane を作り、
  `sodactl agent start <名前> --kind claude|codex --pane <pane>` で起動する（名前は `aidev-{name_hint}-<用途>` のように、英小文字・数字・`-`・`_` の 32 文字以内）。
  自分の pane から起こせば、自分に連なる関連するエージェントとして、アプリの作業画面に並び、利用者が直接操作できる。
- 線が無い pane（自分の pane から起こしていないもの）は、先に線で結んでから登録する。登録できるのは、自分の pane から線で連なる pane だけ:
  `sodactl graph link add <その pane> <担当の pane> --kind supervise`（<担当の pane> は自分の pane。環境変数 `SODA_PANE_ID`）
  `sodactl plugin call aidev work-agent-register --tab {tab_id} --params '{{"slug":"{slug}","paneId":"<pane>"}}'`
- 補助のエージェントの結果は自分で確かめ（`sodactl agent read <名前>`）、不要になったものは閉じる。利用者に見えない所で長く放置しない。
- 外部への公開（push・PR・merge 等）は、指示された範囲でだけ行う。
"#
    )
}

/// Short instruction directing an agent to read the generated role prompt file.
pub fn read_file_instruction(file: &str, role: &str) -> String {
    let file_json = json!(file).to_string();
    format!(
        "{role}の役割と指示を {file_json} に書きました。このファイルを読んで、その役割で動いてください。"
    )
}

/// Resume notification for the supervisor with the current tab ID.
pub fn supervisor_resume_note(tab_id: &str) -> String {
    format!(
        "再開しました。いまのアプリのタブは {tab_id} です。以後の sodactl plugin call aidev … --tab にはこの ID を使ってください（呼び方は最初の役割のとおり）。.aidev と担当の状況を確かめ、利用者へ報告して、指示を待ってください。新しい作業は始めないでください。PJ フォルダの外は変更せず、外のコマンドも指示なしには流さないでください。"
    )
}

/// Resume notification for a worker with the current tab ID.
pub fn worker_resume_note(slug: &str, tab_id: &str) -> String {
    format!(
        "再開しました。いまのアプリのタブは {tab_id} です。以後の sodactl plugin call aidev … --tab にはこの ID を使ってください。作業 {slug} の状況（.aidev/works/{slug}）を確かめ、worker-report で監督へ報告して、指示を待ってください。新しい作業は始めないでください。PJ フォルダの外は変更せず、外のコマンドも指示なしには流さないでください。"
    )
}

/// Trigger prompt sent along the worker -> supervisor graph link.
pub fn trigger_prompt(slug: &str) -> String {
    format!(
        "aidev の担当 {slug} が一区切りつきました。結果を確かめ、次を判断してください。\n{{output}}"
    )
}

/// Delegation instruction sent to the supervisor from the UI.
pub fn delegate_instruction(slug: &str) -> String {
    format!("作業 {slug} を担当エージェントで進めてください。")
}

/// Prompt written to `<project>/.soda/aidev/prompts/operator-*.md` for operator-side agents.
pub fn operator_prompt(root: &str, slug: Option<&str>, instruction: &str) -> String {
    let role = match slug {
        Some(s) => format!("作業 {s} の担当"),
        None => "aidev の監督".to_owned(),
    };
    let root_json = json!(root).to_string();
    let body = match slug {
        Some(s) => format!("担当の作業: {s}\n指示: {instruction}"),
        None => "利用者の指示を整理し、担当へ作業を割り当てます。".to_owned(),
    };
    let report_part = match slug {
        Some(s) => {
            let slug_json = json!(s).to_string();
            format!(
                "進捗・完了・質問はworker-report {{slug:{slug_json},status:\"progress\"|\"done\"|\"question\"|\"blocked\"|\"failed\",message:\"本文\"}}へ報告してください。"
            )
        }
        None => "works-list、work-get、worker-start、worker-prompt、agents-listを使って担当を管理し、report {message,level}で利用者へ報告します。担当ごとの起動には操作元で利用者の起動確認が必要です。自分でローカルサブエージェントを起動しないでください。".to_owned(),
    };
    format!(
        "# {role}\n\n接続先PJ {root_json} のaidevスキルをremote_workで検出・読み込みし、開発を進めます。.aidev/の状態はaidev CLIと工程スキルだけが更新します。ファイル・Git・テスト・メモは全て接続先PCです。\n\n{body}\n\nプラグイン操作はremote_work {{operation:\"plugin\",request:{{action:\"operations\"}}}}で一覧を読み、request:{{action:\"call\",name:<操作名>,params:<引数>}}で使います。sodactlを操作元で実行しないでください。\n{report_part}\n利用者への質問・資料確認はask_userを使い、接続先Markdownを読んだ本文をdocumentsへ渡してください。進捗や質問・完了はアプリへ報告し、工程間は利用者の承認に従います。外部へのpush・PR・mergeは利用者に指定された範囲だけです。\n"
    )
}

fn build_name_hint(slug: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in slug.to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    let clipped: String = trimmed.chars().take(12).collect();
    if clipped.is_empty() {
        "work".to_owned()
    } else {
        clipped
    }
}
