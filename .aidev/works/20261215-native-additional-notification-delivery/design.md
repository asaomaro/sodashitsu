# 仕様設計: 対象となる追加の通知配信を受け取る（T8.17.additional-delivery）

## 1. TUI 外側端末通知モジュール（`crates/tui/src/notify.rs`）
- `pub(crate) enum Delivery { Osc9, Osc99, Osc777, Bell, None }`
- `Delivery::from_env()` / `Delivery::resolve(pref: Option<&str>, env: impl Fn(&str) -> Option<String>)`:
  - `SODA_TUI_NOTIFY_DELIVERY`（大小文字無視・trim）: `"osc9"` → `Osc9`、`"osc99"` → `Osc99`、`"osc777"` → `Osc777`、`"bell"` → `Bell`、`"off"` | `"none"` → `None`、`"auto"` または未設定／未知値 → 自動判定へフォールバック。
  - 自動判定（Node 版 `terminalNotify.ts` と同一順位）:
    1. `TERM_PROGRAM` が `"ghostty"` / `"iTerm.app"` / `"WezTerm"` → `Osc9`
    2. `KITTY_WINDOW_ID` 非空 → `Osc99`
    3. `GHOSTTY_RESOURCES_DIR` 非空 → `Osc9`
    4. `TERM` が `"xterm-ghostty"` → `Osc9`、`"xterm-kitty"` → `Osc99`、`wezterm` を含む → `Osc9`
    5. `WT_SESSION` 非空 → `Osc777`
    6. それ以外 → `None`
- `sanitize_text(text: &str) -> String`:
  - `\n`, `\r`, `\t` → `' '`
  - `cp <= 0x1F || (0x7F..=0x9F).contains(&cp)` → 除去（ESC・BEL・CSI・ST・CAN・SUB を完全に防ぐ）
  - それ以外 → そのまま保持
- `wrap_tmux(seq: &str) -> String`:
  - `\x1bPtmux;{seq with \x1b -> \x1b\x1b}\x1b\\`
- `notification_sequence(delivery: Delivery, title: &str, body: &str, tmux: bool) -> String`:
  - `Osc9`: `\x1b]9;{t}: {b}\x1b\\`（`b` 空なら `\x1b]9;{t}\x1b\\`）
  - `Osc99`: `b` 非空なら `\x1b]99;i=1:d=0;{t}\x1b\\\x1b]99;i=1:p=body;{b}\x1b\\`、空なら `\x1b]99;;{t}\x1b\\`
  - `Osc777`: `\x1b]777;notify;{t.replace(';', "，")};{b.replace(';', "，")}\x1b\\`
  - `Bell`: `"\x07"`（tmux ラップ不要）
  - `None`: `""`
  - `Bell` / `None` 以外で `tmux == true` のとき `wrap_tmux` を適用。
- `pub(crate) struct Tracker`:
  - `delivery: Delivery`, `tmux: bool`, `baseline: bool`, `seen: HashSet<Uuid>`
  - `Tracker::from_env()` / `Tracker::new(delivery, tmux)`
  - `reset(&mut self)`: `self.baseline = false; self.seen.clear();`
  - `observe(&mut self, rows: &[LiveNotice], is_unviewed: impl Fn(&LiveNotice) -> bool, active_pane: Option<Uuid>, label_of: impl Fn(Uuid) -> String) -> Vec<String>`:
    - `Delivery::None` のときは即空 Vec（`baseline`/`seen` だけ維持）。
    - `seen.retain(|id| rows.iter().any(|r| r.notice.notice_id == *id))`
    - `!self.baseline` のときは `rows` の全 `notice_id` を `seen` へ登録し `self.baseline = true`、空 Vec を返す。
    - `self.baseline` のときは新規の `row.notice.notice_id` を `seen` へ登録し、`is_unviewed(row)`（`waiting_status(*row).is_none()`、すなわち先送り済み `Deferred` を除外した未閲覧通知）かつ `Some(row.target.pane_id) != active_pane` ならタイトル（`Kind::Waiting => "入力待ち"`, `Kind::Completed => "完了"`）＋非空本文（`label_of(row.target.pane_id)`：ペインラベルがあればそれ、なければ短いペイン ID 8 文字）で `notification_sequence` を生成して返す。

## 2. `crates/tui/src/view/tab.rs` および `crates/tui/src/connection/tab.rs` 結線
- `crates/tui/src/connection/tab.rs`:
  - `pub(crate) fn waiting_ready(&self) -> bool`（`self.waiting.as_ref().is_some_and(Waiting::is_active)`）を公開する。
  - `TabConnection::receive()`（L1753 付近）で `waiting.accept_reply(...)` が初回空スナップショット（`[]`）で `false` を返しつつ `State::Active` へ遷移した場合でも `TabEvent::WaitingChanged` を発火するよう、初回 active 化（`!was_active && waiting.is_active()`）でも `TabEvent::WaitingChanged` を返す（既存 `waiting.rs:183` 単体試験は不変更で維持）。
- `crates/tui/src/view/tab.rs`:
  - `Viewer<'a>` に `outer_notify: crate::notify::Tracker` を追加（`Tracker::from_env()` で初期化）。
  - `async fn deliver_outer_notifications(&mut self) -> Result<Option<Exit>, Error>` を実装: `self.connection.waiting_ready()` が true のとき `visible_waiting_rows()`、`waiting_status(*row).is_none()`、`self.active`、およびペインラベル／8 文字 ID フォールバックを渡して得られた各シーケンスを `self.write(&seq, None).await?` で書き出し、`Some(exit)` を上位へ伝播する。
  - `Event::Socket(TabEvent::WaitingChanged)`（通常ループ L1683）で `if let Some(exit) = self.deliver_outer_notifications().await? { return Ok(Some(exit)); }` を呼ぶ。
  - オーバーレイ待機中の `paused_overlay_event`（L3295 付近）でも `TabEvent::WaitingChanged` 受信時に `outer_notify.observe(...)` で得られたシーケンスを `self.terminal.write_all`（または `deliver_outer_notifications`）で外側端末へ書き出す。
  - リセット箇所:
    - マシン切替（`machine.rs` `attach_viewer` → `new_viewer`）は新規 `Viewer` 生成により自動初期化。
    - 再接続（`Viewer::reconnect`, L1061 付近）で `self.outer_notify.reset()` を呼ぶ。
    - ワークスペース切替（`Viewer::display_tab_with_stopped`, L4099 付近）で `self.connection.selection.scope.workspace != connection.selection.scope.workspace` のとき `self.outer_notify.reset()` を呼ぶ。
- `docs/tui.md`: 外側端末通知（`OSC 9` / `OSC 99` / `OSC 777` / `BEL`・tmux パススルー・`SODA_TUI_NOTIFY_DELIVERY`）を簡潔に追記する。

## 3. E2E 検証設計（`scripts/smoke_additional_notification_delivery.py`）
1. **TUI 外側端末通知配信（実 `soda` 通常 TUI＋実外側 PTY）**:
   - 隔離 `soda serve` 上で Tab 1（Claude フック完了ペイン）と Tab 2（通常シェル、フォーカス先）を作成。
   - 外側 PTY 上で `soda --state-dir <state>` を起動し、Tab 2 を表示中に Tab 1 へ正規 `Stop` 完了通知を発生させ、以下の 6 条件を順に検証:
     - `TERM_PROGRAM=WezTerm` → 生バイト列に `\x1b]9;完了: ... \x1b\\` が届くこと
     - `KITTY_WINDOW_ID=1` → 生バイト列に `\x1b]99;i=1:d=0;完了\x1b\\\x1b]99;i=1:p=body;...\x1b\\` が届くこと
     - `WT_SESSION=1` → 生バイト列に `\x1b]777;notify;完了;...\x1b\\` が届くこと
     - `SODA_TUI_NOTIFY_DELIVERY=bell` → `\x07` が届くこと
     - `TERM_PROGRAM=WezTerm` + `TMUX=/tmp/tmux-1000/default,1,0` → `\x1bPtmux;\x1b\x1b]9;完了: ...\x1b\x1b\\\x1b\\` が届くこと
     - `SODA_TUI_NOTIFY_DELIVERY=off` → OSC 9/99/777 シーケンスが出力されないこと
   - 加えて、Tab 1（通知対象ペイン）を直接表示中に完了通知を発生させた場合は外側端末通知シーケンスが出力されないこと（同ペイン抑止）。
2. **採用版 Vue の Web Audio `ToneSound` 配信（実 Chromium）**:
   - `page.addInitScript` で `window.AudioContext` の `createOscillator().start` 呼び出し回数と `AudioContext.state` を観測（製品実装は変えずプロキシ観測のみ）。
   - ログイン後、設定ダイアログで通知音トグルを「入」にし（ユーザー操作により `AudioContext` 解放を確認）、同一コンテキスト内で 2 つ目のブラウザーページ（`about:blank`）を開いてフォーカスする（Sodashitsu 側が `!document.hasFocus()` の非フォーカス状態になる）。
   - その状態で Tab 1 へ完了通知を発生させ、`oscillatorStarts >= 1`（`ToneSound.play('done')` 発火）と `pageErrors == 0` を確認。
   - 負対照として、Sodashitsu ページへフォーカスを戻して通知音トグルを「切」にし、再び非フォーカス状態で完了通知を発生させても `oscillatorStarts` が増えないことを確認。
