# 調査 — 追加入力の待機報告

## 調査の問い

- 既存のローカル報告、開始・終了、通常の端末入力は同じペインとrunをどこで照合するか。
- CLIの公式フックは、いつ利用者の入力を待っていることを報告するか。失効を伝えられるイベントは何か。
- 実PTYで認証、更新、回収、既存入口からのアクセス制限をどう検証できるか。

## 判明した事実と実装の起点

- `crates/protocol/src/agent_report.rs::{Event, Reports}` は開始・終了・子の報告を区別する。開始済みのengineとsessionの比較は `State::matches`。同じ会話の再開では既存の子一覧を保つ。報告用の包みと閉じた応答は `crates/protocol/src/pane_invocation.rs::{Request,Reply}` にある。
- `crates/server/src/runtime/panes/hub.rs::{Hub::invoke, Hub::invocation_slot}` は現在のpaneとrun、停止状態、現在のPTY、当該runの認証を照合する。同じOSアカウントで認証材にアクセスできるプログラムも報告できる。これはペイン内の報告の認証であり、特定の実行ファイルの身元確認は扱わない。 [既存の報告の仕様](../../../docs/agent-reports.md)
- `runtime/panes/hub.rs::Operation::Input` は通常の接続権限と現在runを検査する。 `runtime/panes/owner.rs::Control::Input` は認証を再確認してPTYへの入力キューに本文を入れる。Hubは入力受理に合わせて同じスロットの待機情報を変更できる。端末が出力に反応して自動生成するプロトコル応答は同じAPI経路を使わない。
- Claude Codeの `Notification: idle_prompt` は最終応答から約60秒、キー入力とバックグラウンドのエージェントの稼働がない時の報告。`permission_prompt` は承認を求める別イベント。型は `notification_type` に入る。 [Claude CodeのNotification](https://code.claude.com/docs/en/hooks#notification)
- Claude CodeとCodexの `UserPromptSubmit` は入力が送信された時に動き、本文も渡される。フックの種別とsessionだけで待機の撤回を作れる。Claude CodeとCodexの `Stop` は動作を継続できるため、待機の証拠に選べる公式イベントをCodexの端末CLI経路では確認できていない。 [Claude CodeのUserPromptSubmit](https://code.claude.com/docs/en/hooks#userpromptsubmit) [Codexのフック](https://learn.chatgpt.com/docs/hooks)
- `crates/sodactl/src/agent_hook.rs::parse_hook` は公式フックの標準入力を有界のJSONとして読み、報告先の認証に使う標準入力と環境を既存のCLI経路に限定する。報告のタイムアウトは500ms、通常イベントの本文は32KiBまで。実CLIを子にした隔離サーバー検証は `scripts/smoke_pane_invocation.py`。実PTY・ソケット・HTTP・古いrunの試験は `crates/server/src/runtime/panes/tests/agent_reports.rs::actual_pane_reports_are_current_and_local_only`。

## 申し送り

待機報告は有効期間付きの候補として扱う。報告と実入力を結線する後続では、現行runと通常ログイン・物理接続を照合し、待機後の入力の競合と書き込み結果を別途検証する。実CLIの公式形式は隔離した実PTYへ入力できる。公式エンジンがイベントを発火するところからの受け入れは、現在のアカウントや稼働中の設定に触れずに検証できる段階で扱う。
