# タスク: 画面からの拡張管理

## 方針 / 順序
core契約→server所有/認証→typed client→Vue導線→統合/文書。5task直列、依存は各task行が正典。共同結線の中規模で25product files以内を見込むためsubtask化しない。新規のprimary実装はroot、独立contextは点検だけ。T1–T4は公開protocol/状態/保存/権限/focus所有の重要taskなので個別taskcheck、T5 test/doc主体はcrossへ（製品修正を含んだ場合は記録して重要taskcheckへ追加）。各task local commit、pushは親全task完了後だけ。

## リスク / 留意点
画面IDを自己申告の文字列で許可せず、実live grantをeffect ownerへ渡す。queuedからのcaller取消、core ticketの実完了時刻と結果、32件journal枠とqueue8の受理を一致させる。旧設定/互換readerは作らない。readonly管理でpublish/reloadを起こさず、full候補は1件だけ。response上限やfocus/closed dialog/late replyは既存端末の安全を退行させない。

## テスト方針
- T1: core same-lock digestとmetadata、実Storeのwrite結果/completed_at（cloneで不変・最終publish前に設定）、screen拒否・stale/現行判断。既存controller Rust/Node smokeも更新して確認。
- T2: live/別session/偽/closed grant、strict入力、journal queued→rejected/ticket、sameID/満杯/TTL/evict/所有、caller取消/切断/保存中停止、Storeエラーとeffect/cleanupを実HTTP/IO fixtureで確認。既存rootserver全体を適切な時点で実行。
- T3: current response型/最大log/metadata、実read byte上限/UTF8、read取消とmutation非再送、captured connection/epoch/operation UUIDの単体検証。
- T4/T5: 実browserのDOM/frame/activeElement/geometryで一覧→全登録→確認→確定/取消、keyboard、390px、背面PTY入力非漏洩、late/対象消滅/再open、同session再接続の結果readを確認。rootが代表screenshotを目視。
- 修正由来の回帰はfix-only負対照→実build失敗→元bytes/SHA厳密復元→再build正対照。原ログを保存、負対照と他build/edit/reviewerを重ねない。
- final scoped Rust/Vue tests/build/fmt/clippy、実Rust/Node/HTTPと既存browser、committed外部worktree独立targetで18恒久smokes（config exact復元、埋込asset bytes照合）、fresh finalと修正差分再review。既に通った全体を理由なく二重実行しない。

## チェックリスト
- [x] T1: coreの整合metadata・digest受理・保存完了時刻を提供
  対象: research A2 `crates/extension-host/src/controller/runtime.rs::{View,Controller::snapshot,registrations}` と新規candidate getter、`controller/actions.rs::{WriteTicket,set_enabled,start_write_checked}`、使用5callの`examples/controller_smoke.rs`/`tests/controller_runtime.rs`
  依存: なし
  AC: AC1, AC3, AC4, AC5, AC8, AC9
  検証: current候補/metadata整合、wrong digest無変更、実保存/clone完了時刻、既存screen/保存/失効testsとcontroller smoke。重要taskcheck後local commit。
- [x] T2: 実画面grantと有界journal・管理HTTPを結線
  対象: research A1/A3/A4 `crates/server/src/runtime/lifecycle.rs::{Clients,ConnectionGrant}`、`extensions.rs::{Host,Operation,call,run,view}` と新規`extensions/control.rs`/`journal.rs`、`http.rs::extension_operation`、新規`server/tests/extension_controls.rs`（必要な所有単体は同module内）、`scripts/smoke --extensions`の新試験入口追加、既存`server/tests/terminal_stream.rs`の再起動fixture準備待機（D11）
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC9
  検証: 真の接続/同session/失効/closed/架空ID、key/digest/body、queued記録/受理前permit・dup/cap/TTL/evict、ticket分類とcaller取消/stop時lease・失効、Node NDJSON管理unsupported。重要taskcheck後local commit。
- [x] T3: bounded typed管理HTTPと既知operation IDの復旧を追加
  対象: research A5 `web/src/client.ts::{http,requireReady,connection,epoch}`、新規`web/src/extensions.ts`、`web/tests/client.test.ts`/新規`extensions.test.ts`、共通入力`web/tests/extension-fixtures.ts`
  依存: T2
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC9
  検証: strict current型/metadata/candidate/result、2MiB/128KiB/16KiBと既定64KiB維持、read取消、known UUIDとcaptured epoch/connection、Unknown時readのみ・変更非再送。重要taskcheck後local commit。
- [x] T4: 最小Vue管理画面・明示確認・focus/input境界を実装
  対象: research A6 `web/src/App.vue::{template,phase,blocked,dialogClosed}`、新規`components/ExtensionManager.vue`、`style.css`、`web/tests/browser.spec.ts`の共通Harnessを新規`web/tests/harness.ts`へ抽出、`scripts/smoke --web`の試験native peer build/env、基本の新規`web/tests/extensions-browser.spec.ts`、`web/playwright.config.ts`の対象追加とVue埋込dist更新
  依存: T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC9, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 既存Rust/Node peerによる一覧/候補/operation表示、全JSON/root/許可、確認/取消/close、認証切替、keyboard/focus、read loop close停止、390pxと背面PTY非漏洩、既存27browser維持。重要taskcheck後local commit。
- [x] T5: 信頼・保存・相互作用の競合試験と利用者文書を仕上げる
  対象: research A7 `server/tests/extension_controls.rs` と既存`extension_runtime*`、`web/tests/extensions-browser.spec.ts`/fixture、`docs/extensions-host.md`/`docs/migration/progress.md`と親T7進捗、work証跡/外部smoke driver、`web/src/components/ExtensionManager.vue`のfocus補正・`.aidev/config.yml`のcommand deadline・`web/tests/harness.ts`のEOF整形
  依存: T4
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC9, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: stale候補/別root/有効化は未承認迂回不可、承認/拒否/取り消しと通常restart、caller応答喪失/再接続readのみ・TTL、IO失敗/進行中shutdown、late結果/対象消滅/再open/login、実screenshot。背景read/submit/result破棄のfocus修正とsmoke全体deadline調整を含むため重要taskcheckを追加（D16）。外部committed smokeはtest工程のゲートで実行し、task自体はscoped検証/文書後local commit。

## 全体ゲート
全task後crossでHTTP→grant→core→journal→UIの受理/失効/結果/focusを横断点検。test工程で外部committed own-target smoke、fresh context final、必要な差し戻しと再test/差分再review、strict verify、local deliver。親T7全体とT13を本leafだけで完了にしない。
