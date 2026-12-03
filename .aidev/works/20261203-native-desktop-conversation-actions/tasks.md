# タスク: ネイティブ会話からの専用エージェント操作

## 実装方針

[要件](requirements.md)・[設計](design.md)・[構造設計](architecture.md)に従い、専用対象の作成からGTKでの送信、停止、再開始までを一つのworkで受け入れる。同じ公開契約と専用runの所有に依存するため、三つのタスクで段階的にコミットする。

## 作業順序と依存関係

下の `依存:` に従う。先にサーバーの専用操作を実PTYまで検証し、その契約にGTKをつなぐ。最後に通常配布物で一連の操作と既存経路を確かめる。

## リスク / 留意点

- 保存上の専用対象、現在のrun、固定actor、ログインと接続は別々に変化する。起動の予約・PTYへの物理書き込み・停止の各所有境界で再照合する。応答を待つ側と結果を決着させる側を分け、結果不明時の照会で変更を再実行しない。
- T1は状態・保存・権限・実行と結果の所有、T2は接続世代・編集版・保留結果に対して別コンテキストの `aidev taskcheck` を行う。T3の試験・利用手順は全タスク後のcrossに含める。
- Terraは担当ファイルの読取り・編集を行う。rootが実コマンド、検証、aidevゲートとGit操作を担当し、各タスクの検証・必要な独立点検後にローカルコミットして、その都度作業ブランチへpushする。

## テスト方針

- 隔離state・port・設定ディレクトリ、仮の通常ログイン、Claude/Codexの対話fixtureを使う。認証・予約保存・子の所有・送信の分割結果は該当Rustテストと実PTYで確認する。GTKの操作と描画・フォーカスは隔離X11とAT-SPIで判定し、サーバー要求とPTYの記録を副作用の判定に使う。 [E2E観測規約](../../conventions/e2e-observe-browser.md)
- 不具合修正に回帰テストを足す場合は、修正箇所だけを外した隔離対照で、同じ試験の狙ったassertionが失敗することを観測する。未実装API、コンパイル不成立、環境準備の失敗は負対照としない。配布物を使う対照は再ビルドし、対照の生出力を残す。ソースを固定した修正済み版との一致を確認し、保存した同じ通常版成果物で正例を再実行する。 [回帰テスト規約](../../conventions/regression-negative-control.md)
- 既存のrelease targetを再利用し、`cargo test --release --locked` と `cargo fmt -- --check` を使う。タスク検証の結果は結合検証へ引き継ぐ。正式検証ではソースSHA・実行モード・通常版バイナリを固定し、試験中のソースや設定の変更を挟まず、結果を `test-result.md` に記録する。

## タスク

- [x] T1: 専用会話のWS契約、保存、開始・送信・停止と結果回収を実装する。
      対象: `crates/protocol/src/desktop_conversation.rs`、`crates/server/src/runtime/desktop_conversation.rs`、`crates/server/src/runtime/panes/desktop_conversation.rs`、`crates/server/src/runtime/panes/tests/desktop_conversation.rs`（新規）。既存の入口は `crates/pty/src/linux/mod.rs:Pty::from_owned`、`crates/pty/src/linux/observation.rs:ProcessImage`（専用native起動証拠と純比較）、`crates/domain/src/lib.rs:SessionDocument`、`crates/server/src/runtime/storage.rs:StateFiles`、`crates/server/src/runtime/transport.rs:accepted`、`crates/server/src/runtime/ws.rs:json_send`、`crates/server/src/runtime/operator_requests.rs:OperatorLaunch`、`crates/server/src/runtime/operator_requests/machine.rs:WorkingDirectory`、`crates/server/src/runtime/panes/hub.rs:State::publish_domain`、`crates/server/src/runtime/panes/operator_jobs.rs:execute`、`crates/server/src/runtime/panes/prompt_input.rs:PromptScope`、`crates/server/src/runtime/panes/owner.rs:PromptAuthority`、`crates/server/src/runtime/panes/stop_jobs.rs:State::stop_job`。根拠はresearch F3–F6と構造設計。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
      点検: 保存と公開形式の分離、通常編集後・再起動後の対応、操作票の期限・容量・同時開始と重複、対象移動・交代・認証失効、受付後の切断を確認する。実PTYで起動したactor以外の拒否、本文とEnter、未送信・部分・不明、停止の回収を観測する。既存operator・actor観測・セッション保存の関連テストも通す。

- [x] T2: 専用会話をGTKに結線し、引数省略での専用入口と固定runの閲覧入口を扱う。
      対象: `crates/desktop-assistant/src/conversation/actions.rs`（新規の専用ワーカー側処理）、`crates/desktop-assistant/src/conversation.rs:follow,Transcript`、`crates/desktop-assistant/src/linux/conversation_window.rs:Options::parse,run,window,render`、`crates/desktop-assistant/src/main.rs:linux::run`、`crates/desktop-assistant/src/preferences.rs:Store::device_id`。参照は `crates/desktop-assistant/src/linux/reminders_window.rs` の確認と取消。根拠はresearch F7、GTKの確認、構造設計。
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 引数の組み合わせ、接続世代とactor・会話sourceの交代、処理中の重複抑止、応答喪失からの照会と明示解除、編集版の異なる遅延結果をワーカーのテストで確認する。明示した操作だけを発行し、固定run閲覧は既存経路を使うことを確認する。

- [x] T3: 実サーバー・GTK・PTYの結合検証、閲覧と通常PTYの回帰確認、利用手順を揃える。
      対象: `scripts/smoke_desktop_conversation_actions.py` と `scripts/smoke --desktop-conversation-actions`（新規）、`docs/desktop-assistant.md` の会話・接続先の節。 `crates/server/src/runtime/desktop_conversation/tests/boundaries.rs` の実Hub移動・旧操作拒否・本文byte上限の結合検証も含む。再利用の起点は `scripts/smoke_desktop_conversation.py:verify_progress,replace_source,disconnect_and_revoke`、`scripts/smoke_operator_launch.py:exercise`、`scripts/desktop_accessibility.py:until` と既存 `scripts/smoke --desktop-conversation`。根拠はresearchの実装アンカーと設計の受け入れ基準。
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: キーだけで起動・複数行編集・送信・停止・再開始を一巡し、別端末、取消、窓閉鎖、接続復帰、結果不明とフォーカスを実GTKで観測する。既存の固定run閲覧と通常PTYの操作も同じ候補で確認する。専用会話の起動、入力できる条件、停止と結果照会を利用手順に記載する。

## 着地

全タスク後にcrossを行う。コミットを固定し、作業フォルダ外の別worktreeで通常配布物を使う正式 `aidev smoke` を通す。結合検証後に実装と別コンテキストの独立最終レビューを行い、修正があれば影響範囲の再検証と差分の再レビューを行う。aidevのstrict検査を経て、PRを作成せず `--no-ff` でmainへ統合しpushする。固定進捗 `T10.01.conversation-actions` と親台帳を受け入れの証跡に合わせて同期する。
