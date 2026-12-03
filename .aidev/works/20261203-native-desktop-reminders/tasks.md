# タスク: Linuxデスクトップの端末別リマインダー

## 実装方針

[要件](requirements.md)・[設計](design.md)・[構造設計](architecture.md)に従い、共有HTTP契約と保存、GTKの利用経路、音声と結合検証を組み立てる。各タスクは個別に検証できるが、一回予約から確認済み保存までが利用者へ届ける単位なので、同じwork内の段階的なコミットとする。

## 作業順序と依存関係

下の `依存:` に従う。サーバーの期限・保存・認証を先に単独で観測し、次にその通常HTTPをGTKから操作する。音声はGTKの現在世代の新着と終了処理へ結線する。

## リスク / 留意点

- リマインダー専用文書の破損や確定失敗を一般機能へ波及させない。新しい `StateFiles` メソッドは `load_graph_links`・`save_graph_links`・`settle_domain` の既存プリミティブと効果判定を参照する。全エラーで `clients.fault()` を行う経路をそのまま使うと専用の障害境界を失う。
- 保存結果不明とHTTP応答喪失を別に観測する。認証、端末ID、対象ID、確定revision、接続世代の照合を各所有境界で扱う。音声の停止はCLI終了と担当する子の回収まで確認する。
- T1は状態・永続化・認証、T2はインストールID・接続世代・変更結果、T3は音声プロセスの所有に対して、それぞれ別コンテキストの `aidev taskcheck` を通す。試験・利用手順だけの点検は全体のcrossにまとめる。

## テスト方針

- 期限の境界・直列化・破損・保存効果は制御した時刻とIOで確認し、実サーバーのスモークでは `smoke_schedule_runtime.py` の `clock()` と同様に実行時のUTC epoch millisecondsから期限を作る。サーバー再起動は元の隔離stateで実施する。通常のコマンド予約を同じサーバーで実行して一覧、結果、履歴も照合する。
- GTKの試験は隔離X11、AT-SPI、実キー・フォーカスと背後の端末入力を観測する。別々の設定ディレクトリと、実行時のepochを既知の `TZ` で変換した日時を使う。UTCでの実到着に加え、夏時間で重複・欠落するローカル日時を固定TZで拒否することを確認する。接続の異常系は隔離したサーバー・失効操作・応答保留または喪失を使い、到達した変更要求数と実際の一覧・表示を記録する。
- 音声は `smoke_voice_python_worker.py` の `SODA_TEST_VOICE_HOME`・`SODA_TEST_VOICE_PYTHON` と `smoke_voice_alsa_playback.py` の `SODA_TEST_APLAY`・隔離ALSA file/nullを入口にする。実GTKから起動したsoda、実CORE・ALSAのPCM、同じ到着の再取得、停止中のCLI・子の退役を確認する。音声不可でも予約と確認済み操作を観測する。
- 実際の不具合修正で回帰テストを追加した場合は、隔離先で修正箇所だけを戻す。配布物を使う場合は対照も再ビルドし、狙ったassertionの失敗を観測する。サブコマンド不存在・usage・環境準備だけの失敗は対照の証跡から除く。元の修正済みファイルとの一致を確認し、修正済み成果物の正例と負対照の生出力を記録する。 [回帰テスト規約](../../conventions/regression-negative-control.md)
- 既存のrelease targetと `cargo test --release --locked` を使い、`cargo fmt -- --check` を実行する。vendorへ再帰する `cargo fmt --all` は避ける。タスクで実施した検証は結果を引き継ぎ、同条件の全体試験を重ねない。
- 正式な `aidev smoke` はコミットSHAを固定し、作業フォルダ外の別worktreeで通常release配布版を起動する。隔離したstate・port・ログインと明示fixtureで全ACを観測し、根拠を `test-result.md` に残す。統合した差分は別コンテキストでcrossと最終レビューを行い、修正差分も再レビューする。

## タスク

- [x] T1: 共有wireと、認証済み一回予約・到着・削除・確認済みのサーバー経路を実装する。
      対象: `crates/protocol/src/desktop_reminders.rs`（新規）と `lib.rs`、`crates/server/src/runtime/{reminders.rs,http/reminders.rs}`（新規）、`runtime/{mod.rs,http.rs,storage.rs,transport.rs,caller.rs}`。参照: `storage.rs::load_graph_links/save_graph_links/settle_domain`、`schedules/{owner.rs,store.rs}`、`scripts/smoke_schedule_runtime.py`。検証入口: `scripts/smoke_desktop_reminders_runtime.py`（新規）。根拠: research A1・A2・A5、構造設計。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      点検: 状態・HTTPテストで期限、容量、削除と到着の競合、確認、認証・端末一致、保存の確定/不明、壊れた専用文書の局所障害を検証する。Pythonの隔離実サーバー試験で認証済みHTTP、再起動、一般予約の共存を観測する。

- [x] T2: GTKの予約・到着一覧と操作を、有界の管理HTTPと永続の端末IDにつなぐ。
      対象: `crates/management-client/src/loopback.rs`、`crates/desktop-assistant/src/{main.rs,lib.rs,preferences.rs}`（端末ID保存を含む）、`crates/desktop-assistant/src/{reminders.rs,linux/reminders_window.rs}`（新規）。参照: `linux/{settings_window.rs,notice_detail_ui.rs}`、`scripts/{smoke_desktop_connection_settings.py,desktop_accessibility.py}`。検証入口: `scripts/smoke_desktop_reminders.py`（新規・T3で拡張）。根拠: research A3・A5・U4、構造設計。
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: IDの同時初期化と不正既存ファイル、日時の変換、認証失効と旧応答、結果不明の再送抑止を検証する。隔離の実GTKでフォーム・本文の開閉、明示操作、キーボードとフォーカスを確認する。

- [ ] T3: 既存音声をGTKの新着と停止へつなぎ、実利用経路と利用手順を揃える。
      対象: `crates/desktop-assistant/src/reminder_voice.rs`（新規）とT2のワーカー・GTK窓、`scripts/smoke_desktop_reminders.py`、`scripts/smoke`、`docs/desktop-assistant.md`。参照: `crates/server/src/bin/soda/voice.rs::render`、`runtime/voice/player.rs::play_wav`、`scripts/{smoke_voice_python_worker.py,smoke_voice_alsa_playback.py}`。根拠: research A4・A5、設計の音声・受け入れ基準。
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 現在世代の新着だけを告知し、重複再生、無効・利用不能、停止、ミュート、失効と終了の回収を観測する。全ACを通す隔離実GTKの検証入口、`scripts/smoke` の `--desktop-reminders`、設定・起動・結果不明を説明する利用手順を揃える。

## 着地

各タスクを検証・独立点検してコミットし、その都度作業ブランチをpushする。固定コミットの正式スモーク、結合検証、独立最終レビュー、aidevのstrict検査を通してから、PRを作らず履歴を保持してmainへ統合しpushする。受け入れの証跡を親T10.01・移行台帳へ同期する。
