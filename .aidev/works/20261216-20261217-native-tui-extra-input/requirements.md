# Requirements: 20261216-20261217-native-tui-extra-input (`T9.02.extra-input`)

## Goal
`T9.02.extra-input`（Linux の追加端末・IME で入力する）を受け入れるため、以下を実装・実環境検証する:
1. `crates/tui` の拡張キー入力（`ExtendedKey` / `Decoder`、`target/release/soda` の `soda tui` で使用）を Kitty keyboard protocol のサブパラメータ・イベント種別（press `:1` / repeat `:2` / release `:3`）・shifted/base レイアウトキー・空修飾子＋関連テキスト・CapsLock/NumLock ロックビット（`HYPER`/`META_KITTY` 非破壊）・機能キーの `:event_type` へ対応させる。
2. 既受入の X11 Fcitx5/Mozc・XTerm `modifyOtherKeys` を越える実環境として、**IBus/Mozc + GTK VTE（隔離 X11）** および **実 Wayland コンポジタ（Sway headless）+ 実 Wayland 端末（`foot`）+ 実 Kitty 拡張キー入力** を実バイナリ（`target/release/soda` の `soda tui`）・実 PTY で検証する。

## Acceptance Criteria
- [ ] AC1: (Kitty keyboard protocol 拡張デコード) `crates/tui/src/input/extended.rs` および `crates/tui/src/input.rs` が以下を正しく処理し、単体試験および実 PTY 統合試験で検証すること:
  - `CSI codepoint[:shifted[:base]][;mod[:event_type]][;text] u`: press (`:1` または省略) と repeat (`:2`) をデコードし、release (`:3`) は破棄する（重複文字・誤バインドを起こさない）。空の修飾子フィールド（例: `CSI 97;;97u`）および `:` の前の省略修飾子（例: `CSI 97;:3u`）は `1` とみなす。
  - Shift のみ押下時の `shifted` コードポイント（例: `49:33;2u` → `!`）を処理する。ロック修飾ビット（CapsLock `64` / NumLock `128`）のみを除去し、`HYPER(16)`・`META_KITTY(32)` は非ゼロ修飾子として保持する（無修飾キーへの誤化けを防ぐ）。
  - 機能キーの `:event_type` 付き CSI（`CSI 1;mod:event_type A..D/F/H/P..S` および `CSI num;mod:event_type ~`）で release (`:3`) を破棄し、press/repeat を標準機能キー（無修飾 `P..=S` は SS3 `\x1bOP`..`\x1bOS`、修飾ありは `\x1b[1;<mod>P..S`）へ正規化してローカル操作・オーバーレイ・実 PTY へ渡す。
  - 既存の XTerm `modifyOtherKeys`（`CSI 27;mod;code~`）および基本 `CSI u`・ローカルバインド・オーバーレイ入力を退行させない。
- [ ] AC2: (実 IBus/Mozc + GTK VTE 検証) 隔離 X11（`Xvfb`）上の実 GTK VTE 端末＋実 `ibus` / `ibus-mozc` で `soda tui` を起動し、変換中（preedit）に実 PTY へ未確定バイトを送らず、確定時に日本語文字列が 1 回だけ実 PTY へ届き、終了時に端末状態（`termios` の canonical/echo 復元および通常画面復帰）が復元されることを検証する。
- [ ] AC3: (実 Wayland 端末検証) 隔離した実 Wayland コンポジタ（`sway` headless）上の実 Wayland 端末（`foot`）で Kitty keyboard protocol（`CSI > 3 u`）有効化状態を含む `soda tui` を起動し、実 Wayland 入力（`wtype` による通常キー・Kitty 拡張キー press/release 抑止・日本語入力）が実 PTY へ届き、終了時に端末状態（`termios`）が復元されることを検証する。
- [ ] AC4: (記録・台帳同期・独立レビュー・厳格検証) `docs/tui.md`・`docs/migration/progress.json`/`progress.md`・親 `tasks.md`・本ワーク `test-result.md`/`review.md`/`decisions.md` を同期し、`migration-progress.py --check --previous`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、独立最終レビュー `FINDINGS: 0`、`./scripts/aidev verify --strict` を通過させて `main` へマージする。
