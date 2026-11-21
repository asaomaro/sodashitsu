# タスク · GitHub Copilot CLIのペイン別利用状況

## 実装方針

固定TypeScript版の数値抽出と経路を起点にし、現行のRustファイル境界・ペイン所有と認証を使う。T1は公開契約と計算、T2はファイルと状態、T3は所有と公開の境界を扱うためタスクごとに独立点検する。T4は実経路と文書を全体crossで確認する。各タスクは検証してから別々にローカルへコミットする。

## テスト方針

固定版 `copilotEvents.test.ts` のイベントに具体値を加えて検証する。開いている記録の状態と進み方、実行IDの交代、Bの物理接続を別々に試す。受け入れは配布版サーバーの隔離worktreeで行う。

## タスク

- [x] T1: Copilotの公開利用状況の型と、固定イベントの数値変換を実装する。
      対象: `crates/protocol/src/agent_usage.rs::{Reading,Usage,Tokens,ContextTokens}`、新しい `crates/agent-usage/src/copilot.rs` と固定版 `copilotEvents.ts::line`、`copilotAdapter.ts::copilotUsageOf`。 [調査A2・A3](research.md#実装アンカー)
      依存: なし
      AC: AC1
      点検: 2つの明示入力の通常入力100、出力30、キャッシュ35/15、推論7、総数180、context 50/100、checkpoint 7、AIC 0.15を照合する。AIC欠落と明示0で公開欄無し、premium 0は明示0。安全なモデル名・時刻、数値上限、巨大な値・不正項目・入力不足とキャッシュが入力を超える場合を検証する。
- [x] T2: 固定の物理記録を追加読取りし、有限状態と現在HTTPへ結ぶ。
      対象: `crates/agent-usage/src/source/copilot.rs::{visit,matching_header}`、`crates/agent-usage/src/source/conversation.rs::revision` と新しい増分読取り、`Sources`、`persist::file::BoundedFile`、 `crates/server/src/runtime/agent_usage.rs::Broker::read`、`crates/server/src/runtime/http/agents.rs::usage`。 [調査A1・A2・A4](research.md#実装アンカー)
      依存: T1
      AC: AC1, AC2, AC3
      点検: 4MiBの窓、1MiBの行上限、位置をまたぐ次の行、最初の256バイトより後ろの型、途中行の無変化と完結後1回加算を試す。各累計121、180、243、scanningの解除と限界でのpartialを確認する。512MiBちょうどの改行で完結する行を加算し、1バイトでも越える行は加算しない。交換17・短縮11・同一サイズでの観測時刻変更・検証印変更はいずれも先頭から再集計する。別開始ID・外部リンク・FD交換を拒否し、取消では最後に確定した位置と累計を保つ。64件を超える追加で破棄したキーを読み直しても二重加算せず、同一UUIDの並行要求には `capacity` を返す。
- [x] T3: 選択済み機器の通常WSに利用状況を結び、公開前に現在報告と接続を照合する。
      対象: `crates/server/src/runtime/ws/conversation.rs::{start,deliver}` と現在利用状況の新メソッド、 `crates/server/src/runtime/agent_usage.rs::Broker` と同ファイルの `read_fixture/publication_fixture`、`crates/server/src/runtime/panes/work_binding.rs::BindingScope::publish_report`。 [調査A4・A5](research.md#実装アンカー)
      依存: T2
      AC: AC3
      点検: 通常ログインWSと現在のTerminalClientで同じ現在ペインの集計を読み、通常のローカルHTTPの数値と一致させる。Summaryの機器actorは `agent_not_found`、失効scopeは旧WSの切断と再接続拒否を確認する。物理I/O中の報告切替と公開直前のrun変更で `agent_changed`。異なる2 UUIDを同時に保留し、第3のUUIDに `capacity`、1件解除後に同じ要求で現在値を返す。相関IDを保ったエラー応答に `result` や数値を含めない。安定した会話・入力経路と、任意の機器HTTPからの利用状況拒否を確認する。
- [x] T4: 通常ログインと実OpenSSH、配布版で利用結果を検証し利用手順を記す。
      対象: `scripts/smoke_agent_copilot_conversation.py` と `scripts/smoke_pane_invocation.py` に倣う隔離試験 `scripts/smoke_agent_copilot_usage.py`、`scripts/smoke --agent-copilot-usage`、 `docs/agent-reports.md`。 [調査A5](research.md#実装アンカー)
      依存: T2, T3
      AC: AC1, AC2, AC3
      点検: 同じUUIDで普通のHTTPのAが180、選択WSを通すBは97。旧機器scopeの既存WSで数値を保留し、実SSH切断では結果無し、再接続だけでBの値を読む。公開欄のAIC・premium・context、途中行を完結した追記後の変化、既存Claude Code・Codex利用状況、Copilot本文と転送・入力の制限を確認する。
