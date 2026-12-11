# タスク分解: Kitty・Sixel の追加画像命令と端末上限の正式受入（T13.01.extra-protocols）

## タスク
- [x] T1: Rust 端末エンジンの Kitty/Sixel 追加命令実装と単体試験（`third_party/alacritty_terminal`, `crates/terminal`）
      AC: AC1, AC2
      検証: `third_party/alacritty_terminal/src/term/{inline_image.rs, cell.rs, kitty_graphics.rs, sixel_graphics.rs, mod.rs}` に design.md §1〜§4 を実装し、`crates/terminal/src/live.rs` に新命令・境界の結合単体試験を追加する。変更ファイル限定の `rustfmt --edition 2024 --config skip_children=true --check`、`cargo test --release --locked --manifest-path third_party/alacritty_terminal/Cargo.toml --lib`、`cargo test --release --locked -p sodashitsu-terminal` を通過させる（重い `soda` release ビルド前に短時間単体で修正を出し切る）。
- [x] T2: 固定 release `soda` 再ビルド・関連サーバー試験・E2E スモーク `scripts/smoke_extra_image_protocols.mjs` 作成と `.aidev/config.yml` 登録
      AC: AC2, AC3, AC4
      検証: T1 固定後に `cargo build --release --locked --bin soda` で `target/release/soda` を 1 回だけ再ビルドし、`sodashitsu-server` の `inline_png`・`kitty`・`sixel` 関連試験（`--release --locked`）を通過させる。続けて `scripts/smoke_extra_image_protocols.mjs` を作成・単独実行（未認証 `401`、実 PTY＋WS `inline_images: true` の Kitty `f=100`/`f=24`＋`C=1`/`a=t`/`a=p`/`a=d`/`a=q`/`t=f` 拒否後回復、Sixel ラスタ省略＋既定 VT340 色/`"2;1`/`#256` 拒否後回復、採用済み Vue 実 Chromium の Sixel 描画確認＋実 PTY エコー・`pageErrors == 0`・レガシー経路 `0` 件）し、`.aidev/config.yml` `smokeCommands`（計 17 本）へ登録する（全体の `./scripts/aidev smoke` 17/17 本は T3 後の `test` 工程で 1 回のみ正式実行する）。
- [x] T3: `docs/web.md`・進捗台帳・親台帳同期および独立横断点検（`cross`）
      AC: AC5
      検証: `docs/web.md` の Kitty/Sixel 対応範囲と上限記述を更新し、`docs/migration/progress.json`（`T13.01.extra-protocols` のみ `accepted`、残余段階とベースライン不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期して `python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。`decisions.md`・`test-result.md` を記録し、独立 `cross` 点検で `FINDINGS: 0` を確認する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `third_party/alacritty_terminal/src/term/{inline_image,cell,kitty_graphics,sixel_graphics,mod}.rs`・`crates/terminal/src/live.rs` | iTerm2/Kitty/Sixel 画像表示・カーソル移動・履歴/消去・通常文字入力 | `alacritty_terminal` 単体、`sodashitsu-terminal` 単体、`sodashitsu-server` (`inline_png`/`kitty`/`sixel`) |
| `scripts/smoke_extra_image_protocols.mjs`・`.aidev/config.yml` | 実 PTY＋WS `inline_images`・採用済み Vue Chromium Sixel/PTY・全スモーク | `node scripts/smoke_extra_image_protocols.mjs`、`./scripts/aidev smoke` |
| `docs/web.md`・`docs/migration/progress.{json,md}`・親台帳 | 仕様記述・進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous <prev>` |
