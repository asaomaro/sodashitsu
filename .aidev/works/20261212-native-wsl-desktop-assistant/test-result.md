# 検証結果: WSLg 上でのネイティブデスクトップ表示の実機確認・正式受入（T10.01.linux-wsl）

## 対象・固定バイナリ
- 基準 HEAD: `a5963028`（`main`）→ 作業ブランチ `feature/native-wsl-desktop-assistant`
- 製品コード変更: なし（既存固定 release バイナリーで全項目通過）
- 新規検証スクリプト: `scripts/smoke_wsl_desktop_assistant.py`
- 固定 release バイナリ SHA-256:
  - `target/release/soda`: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`
  - `target/release/soda-desktop-assistant`: `f89b2dc67f33828adaa6250622e53c16c1f227d0b0f1a98838d67165b15a48a1`

## 実行結果
1. **T1: `soda-desktop-assistant` 既存単体試験（AC1）**:
   - コマンド: `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant`
   - 結果: exit 0（`14 passed; 0 failed; finished in 0.01s`）
2. **T2: 実機 WSLg `DISPLAY=:0` 7 画面 E2E 検証（AC2）**:
   - コマンド: `dbus-run-session -- python3 scripts/smoke_wsl_desktop_assistant.py`
   - 結果: exit 0（所要 ~6s、実機 WSLg `DISPLAY=:0`・`GDK_BACKEND=x11`・実 `WSL_INTEROP`/`WSL_DISTRO_NAME`・隔離 `HOME`/`XDG_*` `0700`）
   - 出力: `ok WSLg desktop assistant smoke (unauth=401, 7 GTK windows on DISPLAY=:0: portrait/portrait-live(担当がいません)/settings/notices/conversation/reminders/screenshot, all closed exit=0, server+same-run PTY alive)`
3. **T3: 文書・進捗台帳整合チェック（AC3, AC5）**:
   - `docs/desktop-assistant.md` に `soda-desktop-assistant` の WSLg 提供水準（`GDK_BACKEND=x11`・7 画面対応・既検証 Linux X11 環境との区別・WSLg Wayland 非対応）を追記。
   - `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev-wsl-assistant.json`: exit 0（`OK: 受入重み 58.06/67 (86.7%）、完全受入 47/67 (70.1%)。段階: 受入済み 162/225 件`、前回 **57.97/67 (86.5%)・161/225** から `+1/11` 増加、残余 `T10.01.*`・`T10.03` およびベースライン定義不変）。
4. **全体スモーク（`./scripts/aidev smoke`、AC4、17/17 本）**:
   - コマンド: `./scripts/aidev smoke`
   - 結果: exit 0（`smoke: pass (exit 0, 17 本)`、所要 4m5s、全 17 本通過）。
5. **独立横断点検（`cross`）**:
   - Round 1 で `FINDINGS: 0`（`./scripts/aidev taskcheck report cross --findings 0` 記録済み）。
