# 検証結果: Kitty・Sixel の追加画像命令と端末上限の正式受入（T13.01.extra-protocols）

## 対象・固定バイナリ
- 基準 HEAD: `49c2e128`（`main`）→ 作業ブランチ `feature/native-extra-image-protocols`
- 変更製品ファイル:
  - `third_party/alacritty_terminal/src/term/{cell.rs, inline_image.rs, kitty_graphics.rs, sixel_graphics.rs, mod.rs}`
  - `crates/terminal/src/live.rs`
- 新規 E2E スモーク: `scripts/smoke_extra_image_protocols.mjs`（`.aidev/config.yml` `smokeCommands` 登録、計 17 本）
- 固定 release バイナリ SHA-256:
  - `target/release/soda`: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`
  - `target/release/sodactl`: `26c8b12567d06b0700578feb0f4bc7231354ddb7878a60aab79283685b427d03`

## 実行結果
1. **T1: `alacritty_terminal`・`sodashitsu-terminal` 単体試験（AC1, AC2）**:
   - `rustfmt --edition 2024 --config skip_children=true --check crates/terminal/src/live.rs third_party/alacritty_terminal/src/term/kitty_graphics.rs`: exit 0
   - `cargo test --release --offline --target-dir target --manifest-path third_party/alacritty_terminal/Cargo.toml --lib`: exit 0（`158 passed; 0 failed`、うち `kitty_graphics`・`sixel_graphics` 12/12 全通過）
   - `cargo test --release --locked -p sodashitsu-terminal`: exit 0（全 73 試験通過、`20 lib + 7 live + 7 native_engine + 8 native_metadata + 4 native_parser + 3 native_width + 12 render + 5 response_role + 7 session`, `0 failed`, `1 ignored`）
2. **T2: 固定 release `soda` 再ビルド・サーバー関連試験・E2E スモーク（AC2, AC3）**:
   - `CARGO_BUILD_JOBS=2 cargo build --release --locked --bin soda`: exit 0（所要 7m48s）
   - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib -- inline_png kitty sixel`: exit 0（`5 passed; 0 failed; finished in 10.41s`）
   - `node scripts/smoke_extra_image_protocols.mjs`: exit 0（所要 17s）
   - 出力: `ok extra image protocols smoke (unauth=401, Kitty f=100/f=24+C=1/a=t+p+d(i/I)/a=q(OK+ENOTSUP)/t=f-recover, Sixel omitted+2param+#256-recover, Chromium Sixel canvas+PTY, pageErrors=0, legacy=0)`
3. **T3: 進捗台帳整合チェック（AC5）**:
   - `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev-extra-img.json`: exit 0（`OK: 受入重み 57.85/67 (86.3%）、完全受入 47/67 (70.1%)。行内訳: 完全 47、部分 19、未受入 1。段階: 受入済み 160/225 件`、前回 **57.76/67 (86.2%)・159/225** から `+1/11` 増加、`T13.01.more-linux`/`T13.01.windows`/`T13.01.macos` は `remaining` 維持、ベースライン定義不変）。
4. **全体スモーク（`./scripts/aidev smoke`、AC4、17/17 本）**:
   - コマンド: `./scripts/aidev smoke`
   - 結果: exit 0（`smoke: pass (exit 0, 17 本)`、所要 4m44s、全 17 本通過）。
5. **独立横断点検（`cross`）**:
   - Round 1 で `FINDINGS: 0`（`./scripts/aidev taskcheck report cross --findings 0` 記録済み）。
