# タスク · 開発Webアプリのプレビュー候補

## 実装方針

固定版の候補の状態、入力と上限を使う。T1は入力・世代・容量、T2は実runの所有とCLI資格、T3は接続の所有と確定に関わるため、タスクごとに独立点検する。試験と文書のT4は全体crossで点検する。各タスクを検証しローカルにコミットする。

## 作業順序と依存関係

下の依存に従う。単独で試せる候補型と操作を先に作り、実runを所有するHubへ接続する。WSとペイン内ソケットでその操作を共用する。

## リスクと留意点

候補を登録する操作は待ち受けや開発サーバーを起動しない。旧run・旧世代と旧機器scopeを別々に試す。購入や実アプリへの接続を必要とせず、試験の入力先は隔離した2台の実サーバーとループバックの確認用ポートに限る。

## テスト方針

固定TypeScriptの `PreviewService.test.ts:16–23` とRustの既存の現在run・選択機器のfixtureを使う。修正後の配布バイナリを外部worktreeで起動し、CLI・ソケット・通常WS・実OpenSSHを検証する。

## タスク

- [x] T1: プロトコルと候補の登録・一覧・停止・削除を実装する。
      対象: 新規 `crates/protocol/src/web_preview.rs` と `crates/server/src/runtime/panes/preview.rs`、固定版 `PreviewService.ts::register/list/app/stop` と `PreviewMethods`。 [調査A1・A2](research.md#実装アンカー)
      依存: なし
      AC: AC1, AC2
      点検: 空・大小文字・80/81 UTF-16単位、port 0/1/65535/65536、型・余剰項目、bind済み管理portを個別に確認する。同名衝突、置換のID維持と新世代、旧世代の停止・削除拒否、現世代で再停止、停止後の明示置換の状態、1ペインの9件目、4ペインに各8件を入れた後で別ペインの33件目を個別に拒否する。満杯時の置換、停止済みの枠の占有、削除後の1件の新規登録を確認する。最大の8件の一覧が改行込み8192バイト以内であることを試す。
- [x] T2: run所有者と現在資格のソケットに候補を結び、配布CLIを追加する。
      対象: `crates/server/src/runtime/mod.rs` のbind済みaddress、 `runtime/panes/hub.rs::{Slot,invoke,invocation_slot}`、`crates/protocol/src/pane_invocation.rs` とサーバーの `runtime/pane_invocation.rs::serve`、 `crates/sodactl/src/pane_invocation.rs` と `preview` コマンド。 [調査A1・A2](research.md#実装アンカー)
      依存: T1
      AC: AC1, AC2
      点検: 既存の接続資格で現在paneを選ぶ。旧run資格、別pane、現在runから旧IDを操作しても状態と容量が変わらないことを確認する。ペイン自体の停止・再開・削除で候補と枠を回収する。CLIの停止・削除は一覧の世代を使い、置換された後の旧世代を送れば固定エラーを返す。
- [ ] T3: ローカルの通常WSと機器TerminalClientの現在scopeから同じ候補を扱う。
      対象: `crates/server/src/runtime/ws`、 `runtime/bridge/dispatch.rs::path_allowed`、 `runtime/panes/mod.rs::Hub`、 `runtime/panes/work_binding.rs::BindingScope::publish_run` とWSで使う接続照合。 [調査A2・A3](research.md#実装アンカー)
      依存: T2
      AC: AC2, AC3
      点検: ログインと現在workspace・pane・run、機器TerminalClientの境界を確認する。接続に紐づく要求を確定前に止めれば変更無し、確定後かつ応答前に止めれば変更を一回分保持し元WSには成功本文を返さない。固定エラーと新しい接続で見える確定状態を突き合わせる。
- [ ] T4: 配布版の実経路を検証し候補操作を文書化する。
      対象: `scripts/smoke`、 `scripts/smoke_pane_invocation.py` と `scripts/smoke_agent_conversation.py::open_scope` を使う新しい隔離試験、 `docs` の操作例。 [調査A4](research.md#実装アンカー)
      依存: T2, T3
      AC: AC1, AC2, AC3
      点検: 実CLI・通常WS・実OpenSSHのA/Bを試す。ループバックアプリに対する実接続数が0のまま、AとB同名・別port、Bだけの置換と停止、旧scopeの一覧・書込み拒否、新scopeのB候補の読み替えを確認する。既存の実SSH接続で、処理確定前と確定後・応答前の同期点ごとに物理切断する。どちらの旧WSにも成功本文がなく、開き直したBの一覧で前者は効果なし、後者は一回分の効果を確認する。同じ隔離stateでサーバーを再起動し、新runの一覧が空で旧IDは拒否され、枠は新規登録に使えることを確認する。通常の質問・表示・端末操作を回帰確認する。
