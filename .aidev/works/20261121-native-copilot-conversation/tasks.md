# タスク · GitHub Copilot CLIの現在の会話

## 実装方針

固定TypeScript版のCopilot記録形式を使い、現在の報告と会話の読取りを拡張する。T1とT2は報告の所有やファイル境界に関わるためタスク単位で独立点検する。T3は実経路の試験と文書を全体crossで点検する。各タスクの区切りで検証し、ローカルにコミットする。

## 作業順序と依存関係

下の依存に従う。T1でCopilot報告を検証し、T2で会話のファイルを読む。T3がこの二つの通常経路を結んだ試験になる。

## リスクと留意点

セッションIDはペイン内報告の現在runから受け、ルートは記録を所有するサーバーから取る。記録の名前と実体の照合、発行前の報告と接続の照合を個別に試験する。入力・転送・SDKの既存engine型を共有の報告と区別する。

## テスト方針

固定版のイベント形を使い、対象経路の境界試験を追加する。同じファイル・同じ会話の再読取り、入替え、旧資格、旧接続のそれぞれを観測する。最終検証はローカルコミットと一致する外部の隔離worktreeを使う。

## タスク

- [x] T1: Copilotのフック開始報告と現在会話の種類を追加し、既存の操作の入力範囲を保持する。
      対象: `crates/protocol/src/{agent_report,agent_conversation}.rs` の `Engine, ReportedEngine, SessionId, Event, State, Reports, Request, Page`、`crates/sodactl/src/agent_hook.rs::parse_hook`、`crates/server/src/runtime/agent_usage.rs::Broker`、`runtime/panes/prompt_input.rs` と同 `scheduled.rs`、`runtime/work_binding/transaction.rs`、`runtime/work_transfer.rs::prepare`。 [調査 A1・A3・A4](research.md#実装アンカー)
      依存: なし
      AC: AC1, AC3
      点検: 固定版の2種の単独キーと同一文字列の両キー、空・非UUID・nil・競合・重複キーを確認する。小文字、大文字、混在およびハイフン無しを区別する。Copilotのwireは開始と固定sourceのみ。現在報告以外の既存の引数・設定・SDKでCopilotを受理しないことと、旧run資格の拒否、別会話報告後に古い会話が現在報告と一致しなくなることを型と報告状態で確認する。送信直前の本文失効はT3で扱う。
- [x] T2: 実行先で記録を選び、現在会話を既存のページとして返す。
      対象: `crates/agent-usage/src/source.rs::Sources/Search/Record`、`source/conversation.rs::Sources::read_record` と新しいCopilotの記録選択、`conversation.rs::record/page`、各関数に隣接するfixture。 [調査 A2](research.md#実装アンカー)
      依存: T1
      AC: AC2, AC3
      点検: 固定版の `session.start` と本文から101件を作り、各role、本文、時刻とページ位置を照合する。1ページ目は1〜100番で `next=end` のoffsetが100番の改行直後、2ページ目は101番だけで `next=null`、`end` は101番の改行直後。開始行の1MiB境界、不完全・別ID・不正JSONを分ける。子の位置2種、非文字列、空白だけ、時刻上限と途中行を確認する。専用ルートと既定ルートから各記録を読む。外部へのリンクと別IDでは記録無しで本文を返さない。 `Sources::after_conversation_open_for_test` でFDを固定した後に実ファイルを入れ替え、別inodeで旧カーソルを送る場合とともに、変更結果（WSで `agent_changed`）と本文無しを確認する。
- [ ] T3: 配布CLIとサーバーの通常経路で、現在のCopilot本文と失効を検証する。
      対象: `scripts/smoke_agent_conversation.py::{report,open_scope,main}` に倣うCopilotの試験、`scripts/smoke`、`crates/server/src/runtime/panes/tests/agent_conversation_ws.rs` と `Broker::before_publication`、`docs/agent-reports.md`。 [調査 A3・A5](research.md#実装アンカー)
      依存: T1, T2
      AC: AC1, AC2, AC3
      点検: 配布CLIの正規・誤入力と旧run資格、通常ログインの現行ページを隔離PTYで確認する。Aの専用 `COPILOT_HOME` と、Aとは別のHOMEを持つBの既定ルートに同じUUID・別本文を配置する。通常ログインでA本文、同じAから実OpenSSHで開いたBのscopeでB本文をそれぞれ比較する。エンコード後の報告切替では `agent_changed` と結果無し、物理切断後は旧scopeから結果無し、再接続の新scopeではB本文を比較する。同じCopilot実行で`work_export_start` と担当入力準備を呼び、受付拒否、書き出し結果無し、PTYへの試験文字列無しを確認する。

## 起動確認

Copilot用の隔離シナリオと、現行の `--agent-reports`、 `--agent-conversation`、 `--agent-session-handoff`、 `--machine-operator-ready-screen` を使う。サーバーが所有する記録、公開時の報告・接続、既存2種の報告・転送・担当入力を観測する。
