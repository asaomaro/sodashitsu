# Requirements: 20261216-20261217-native-tui-extra-linux (`T9.03.extra-linux`)

## Goal
`T9.03.extra-linux`（追加の Linux 端末・Wayland 構成で機能を使う）を受け入れるため、以下を実装・実環境検証する:
1. VTE など OSC 52 書き込み非対応の Linux 端末でもスクロールバックコピーが機能するよう、`crates/tui/src/clipboard.rs` に有界・ローカル限定の OS クリップボード書き込みヘルパー（X11 `xclip` / Wayland `wl-copy`）を追加し、`crates/tui/src/view/tab.rs` のスクロールバックコピー完了経路へ統合する。
2. 既受入の Kitty / XTerm・X11 構成を越える追加 Linux 端末・Wayland 構成として、**隔離 X11 + GTK VTE + `xclip`**（OSC 52 非保存端末でのスクロールバックコピー）および **実 Wayland Sway headless + 実 `foot` 端末 + `wl-copy`/`wl-paste`**（`osc52=disabled` 下の Wayland `wl-copy` スクロールバックコピー・Wayland PNG 画像貼り付け・非対象端末での Sixel テキストフォールバックと通常 PTY 継続）を実バイナリ `target/release/soda` で検証する。

## Acceptance Criteria
- [ ] AC1: (OS クリップボード書き込みヘルパーと単体試験) `crates/tui/src/clipboard.rs` に `write_text(text: &str) -> bool`（およびテスト可能なコマンド構築・上限判定）を実装し、以下を満たすこと:
  - 既存の `local_source()` を再利用し、`SSH_CONNECTION`/`SSH_TTY`/`SSH_CLIENT` 時はローカル OS ヘルパーを起動しない。
  - 64 KiB (`64 * 1024`) 超過および空文字は起動せず `false` を返す。
  - X11 では `xclip -selection clipboard -in`、Wayland では `wl-copy --type text/plain;charset=utf-8` を `stdout(null)`・`stderr(null)`・2 秒タイムアウトで実行し、タイムアウト時は子プロセスを確実に終了・回収する。
  - `crates/tui/src/view/tab.rs` の `Osc52Outcome::Sent` で `clipboard::write_text()` を呼び出し、成功時は `"copy sent to terminal and OS clipboard"`、未実行・失敗時は既存の `"copy sent to terminal; clipboard storage unconfirmed"` を表示する。
- [ ] AC2: (実 GTK VTE + X11 `xclip` スクロールバックコピー検証) 隔離 X11（`Xvfb`）上の実 GTK VTE 端末で `target/release/soda` を起動し、スクロールバック閲覧（`Ctrl+B [`）→ 選択 → コピー（`y`）により、OSC 52 非保存の VTE 環境でも実 X11 クリップボード（`xclip -selection clipboard -out`）へ期待テキストが保存され、通常 PTY 入力へ復帰することを検証する。
- [ ] AC3: (実 Wayland Sway headless + `foot` 検証) 隔離した実 Wayland コンポジタ（`sway 1.9` headless）上の実 Wayland 端末 `foot 1.16.2` で `target/release/soda` を起動し、以下をすべて検証する:
  - `foot.ini` に `osc52=disabled` を設定した状態でスクロールバックコピー（`Ctrl+B [` → 検索・選択 → `y`）を行い、OSC 52 ではなく `wl-copy` ヘルパー経由で実 Wayland クリップボード（`wl-paste`）へ期待テキストが保存されること。
  - 実 Wayland PNG クリップボード（`wl-copy --type image/png`）から `Ctrl+V` で画像が保存され、引用済みパスが実 PTY へ貼り付けられること。
  - `foot`（`TERM=foot`、XTerm 専用 DECRQM 応答を持たないため `docs/tui.md` の契約どおりテキストフォールバック）上でペインが Sixel シーケンスを出力しても画面・通常 PTY 入力が継続し、終了時に `stty -g` が復元されること。
- [ ] AC4: (記録・台帳同期・独立レビュー・厳格検証) `docs/tui.md`・`docs/migration/progress.json`/`progress.md`・親 `tasks.md`・本ワーク `test-result.md`/`review.md`/`decisions.md` を同期し、`migration-progress.py --check --previous`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、独立最終レビュー `FINDINGS: 0`、`./scripts/aidev verify --strict` を通過させて `main` へマージする。
