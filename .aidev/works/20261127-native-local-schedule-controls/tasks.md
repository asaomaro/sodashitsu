# タスク · Linuxローカルの予約をWeb・端末版から運用する

## 実装方針

[要件](requirements.md)と[設計](design.md)を一つのworkで扱う。現在のRustの予約サーバーを各入口へ結線する。状態の受理、接続世代と書込み結果不明を使うタスクは独立点検し、タスクごとに検証してローカルコミットする。

## 作業順序と依存関係

下の `依存:` に従う。定義と照会の契約を最初に確認し、Vue・端末版から同じ動作を確かめる。

## テスト方針

固定配布候補を作業フォルダ外で起動し、明示した隔離状態とポート、実Chromiumと内外PTYを使う。既存の予約サーバー試験を再利用し、予約画面からの保存内容、指示の本文とEnter、シェル出力、履歴の状態と実行IDを照合する。結果不明を作った試験では物理HTTP要求の回数も数える。 [ブラウザー観測](../../conventions/e2e-observe-browser.md) [負の対照](../../conventions/regression-negative-control.md)

## タスク

- [x] T1: 現行の予約RESTと管理WSを型・時刻・接続の既存経路から利用できるようにする。
      対象: `crates/server/src/runtime/http/schedules.rs`、`runtime/ws.rs`、`crates/schedules/src/definition.rs` と `state/wire.rs`、`crates/tui/src/connection.rs`、`web/src/client.ts` と `protocol.ts`。根拠 R2〜R5。
      依存: なし
      AC: AC1, AC2, AC4
      点検: 期限・本文と文書の上限、現行定義、REST・WSの認証と物理接続世代、改訂の再読込、重複送信の抑止、受付不明、手動実行のIDを独立点検する。明示オフセット、夏時間の欠落・重複、不正な暦日とUTCミリ秒範囲、Webと端末版の未編集日時の元ミリ秒を検証する。
- [x] T2: 配布Vueに予約一覧・編集・実行・履歴を結線する。
      対象: `web/src/App.vue`、`web/src/client.ts`、予約画面の新規Vueコンポーネント、`web/tests`。根拠 R1〜R5。
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 送信済み状態、更新中の下書き、接続切替と古い応答の境界を独立点検する。既存のフォーカスと狭い画面を実Chromeで確認する。
- [ ] T3: 通常のLinux端末版に同じ予約一覧・編集・実行・履歴を結線する。
      対象: `crates/tui/src/view.rs`、`view/tab.rs`、`connection.rs`、`crates/tui/src/input.rs`、`docs/tui.md`。根拠 R1〜R5。
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 予約画面と通常PTY入力の隔離、送信済み状態、接続と対象の交代を独立点検する。
- [ ] T4: 固定配布物で予約の一連の操作を検証できるようにし、利用手順を記録する。
      対象: `scripts/smoke`、予約のWeb試験と端末スモークの新規シナリオ、`docs/schedules.md` と `docs/tui.md`。
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: codingで配布スモークを登録し、testで入力・結果・改訂を照合する。予約編集・削除と通常再起動をまたいで同じ実行IDの開始時の定義と結果を確認し、実行失敗・中断・PTY送信結果不明と受付応答不明を別々に観測する。同一世代の古い一覧破棄と必要改訂への再読込、世代切替後の旧REST一覧・成功応答と旧WSの破棄、新接続での低い改訂の受理、重複操作で一要求、受理後のHTTP応答消失と再送0回を観測する。既存の経路でHTTP応答消失の負の対照、Webと端末版の共有、通常の入力への復帰を確認し、workの横断点検と独立最終レビューに渡す。
