# 要件定義: Kitty・Sixel の追加画像命令と端末上限の正式受入（T13.01.extra-protocols）

## 目的
`docs/migration/progress.json` の未受入段階 `T13.01.extra-protocols`（受入済みの範囲を越える画像命令を使う: Kitty と Sixel の残る必須範囲と端末の制限を確認する）について、既存の直接転送 RGBA Kitty（`a=T,f=32,s,v,c,r`）および必須 `"1;1;w;h`＋明示色定義 Sixel に加えて、実利用で必須となる Kitty/Sixel 追加命令を Rust 端末エンジン（`third_party/alacritty_terminal` / `sodashitsu-terminal`）へ有界・安全に実装し、`alacritty_terminal`・`sodashitsu-terminal` 単体試験、実 PTY＋WS `terminal_commit` (`inline_images: true`)、および採用済み Vue 実 Chromium E2E スモークで検証して正式受入する。

## スコープ
- 対象:
  1. **Kitty Graphics 追加命令**（`third_party/alacritty_terminal/src/term/{kitty_graphics.rs, inline_image.rs, mod.rs}`）:
     - `f=24`（RGB 24-bit 直接転送、単発および `m=1`/`m=0` 分割転送）。
     - `f=100`（PNG 直接転送、単発および分割転送、48,000 バイト・1,024 辺・64,000 画素・APNG 拒否・メタデータ除去の既存 PNG 検証を共有、`s`/`v` 省略時は PNG ヘッダ寸法を使用）。
     - `c`/`r` 省略時のセル寸法からの自動算出（端末のセル画素寸法が既知の場合のみ、配置セル数 `<= 1,024` 上限を維持）。
     - `C=1`（複数行 `r > 1` を含む画像配置後にカーソル位置 `(line, col)` を移動せず維持する）および `z=<int>`（z-index パラメータの安全な受理）。
     - 画像 ID 保存・再配置・削除（`a=t,i=<id>` 保存、`a=T,i=<id>` 保存＋表示、`a=p,i=<id>[,c=...,r=...,C=0|1]` 再配置、`a=d[,d=a|A|i|I][,i=<id>]`）。保存上限は 1 端末最大 8 画像（FIFO 退避、`reset_state` で全消去）。`a=d` は対象配置をグリッドから除去し、小文字（`d=a`/`d=i`、および `d` 省略時＝`d=a` 相当）は保存済み画像データを残して後続 `a=p` を可能とし、大文字（`d=A`/`d=I`）は保存済み画像データも解放して後続 `a=p` を無効にする。
     - `a=q`（サポート確認クエリ）: 正常な直接転送問い合わせへ `\x1b_Gi=<id>;OK\x1b\\`（`i` 省略時は `\x1b_G;OK\x1b\\`）を PTY 応答経路へ返し（`q=1`/`q=2` 時は抑制）、未対応の `t=f`/`t=t`/`t=s` 等はファイルや共有メモリを開かず拒否し（`q=2` 以外は `\x1b_Gi=<id>;ENOTSUP\x1b\\` または `\x1b_G;ENOTSUP\x1b\\` を応答）、保留状態や文字端末を壊さない。
  2. **Sixel Graphics 追加命令**（`third_party/alacritty_terminal/src/term/sixel_graphics.rs`）:
     - ラスタ属性 `"Pan;Pad;Ph;Pv` の省略および 2 引数形式 `"Pan;Pad` への対応、ならびに 1:1 以外の整数縦横比（例: VT340 既定 `"2;1`、`1 <= Pan,Pad <= 10`）の受理。
     - VT340 標準 16 色パレット（`#0`〜`#15`）の初期定義により、色定義を省略した Sixel 出力を描画可能にする（未定義の `#16`〜`#255` および `#256` 以上は引き続き拒否）。
  3. **端末上限・安全境界の維持**:
     - 完成 PNG 48,000 バイト、1 辺 1,024 画素、合計 64,000 画素、配置 1,024 セル、1 ペイン 8 資産、Sixel 本文 64 KiB・走査 524,288 画素候補、未完転送 10 秒期限、最大 1,024 分割コマンドの上限を広げない。
     - `t=f`（ファイル）・`t=t`（一時ファイル）・`t=s`（共有メモリ）・`o=z`（圧縮）・アニメーション・Unicode placeholder・`#256` 以上・上限超過は引き続き拒否し、拒否後も通常文字と後続の正常画像・PTY 入力が継続する。
  4. **ビルド・検証・文書・台帳同期**:
     - `third_party/alacritty_terminal` の単体試験を新仕様に合わせて更新し、`cargo test --release --locked --manifest-path third_party/alacritty_terminal/Cargo.toml --lib`、`cargo test --release --locked -p sodashitsu-terminal`、`sodashitsu-server` の関連試験を実行し、固定 release `target/release/soda` を再ビルドする。
     - 隔離環境（`0700`・`umask 077`・`SODA_*`/`DISPLAY`/`WAYLAND_DISPLAY` 除去）の固定 release `target/release/soda`＋実 PTY＋WS `inline_images: true`＋実 Chromium E2E スモーク `scripts/smoke_extra_image_protocols.mjs` を追加し、`.aidev/config.yml` `smokeCommands`（計 17 本）へ登録して `./scripts/aidev smoke` を全通過させる。
     - `docs/web.md` の Kitty/Sixel 対応範囲と上限記述を最新仕様へ更新する。
     - `docs/migration/progress.json`（`T13.01.extra-protocols` → `accepted`、`T13.01.more-linux`/`T13.01.windows`/`T13.01.macos` は `remaining` 維持、ベースライン不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期する。
- 非対象（残差として明記）:
  - `T13.01.more-linux`（追加 Linux/WSL ブラウザー・WebView・IME 組合せ）、`T13.01.windows`、`T13.01.macos` は `remaining` を維持する。
  - 外部ファイル／共有メモリ転送（`t=f`/`t=t`/`t=s`）、zlib 圧縮（`o=z`）、アニメーション、Unicode placeholder は安全・有界の端末制限として非対応を維持し `docs/web.md` に明記する。
  - Node 初回移行・旧互換コードは持ち込まない。`WorkInspection`/`RegistrationEditor` は自動採用しない。

## 受け入れ基準
- [x] AC1: `third_party/alacritty_terminal` 単体試験（`cargo test --release --locked --manifest-path third_party/alacritty_terminal/Cargo.toml --lib`）および `sodashitsu-terminal` 単体試験（`cargo test --release --locked -p sodashitsu-terminal`）で、Kitty `f=24`（RGB）・`f=100`（PNG 単発/分割・メタデータ除去・寸法自動算出）・`c`/`r` 省略自動寸法・`C=1`（複数行 `r > 1` を含むカーソル `(line, col)` 非移動）・`z=<int>`・`a=t`/`a=p`/`a=d`（小文字 `d=a`/`d=i` は配置除去・保存保持、大文字 `d=A`/`d=I` は配置除去＋保存解放、上限 8 退避）・`a=q`（`OK`／`ENOTSUP` 応答、`q=1`/`q=2` 抑制）および `t=f`/`t=t`/`t=s`/`o=z`/上限超過拒否後の継続、ならびに Sixel ラスタ省略・2 引数ラスタ・`"2;1`・VT340 既定 16 色パレットおよび `#16` 未定義/`#256`/上限超過拒否後の継続が全通過する。
- [x] AC2: 既存の `third_party/alacritty_terminal`・`sodashitsu-terminal` 全単体試験および `sodashitsu-server` の `inline_png`・`kitty`・`sixel` 関連試験が退行なく全通過する。
- [x] AC3: 再ビルドした固定 release `target/release/soda` を隔離起動する `scripts/smoke_extra_image_protocols.mjs` で、未認証 `401` 拒否、実 PTY＋WS `terminal_commit`（`inline_images: true`）経由の Kitty `f=100` PNG（分割・自動寸法）・`f=24` RGB＋`C=1`（複数行カーソル非移動）・`a=t`/`a=p`/`a=d`（`d=i` 後再配置可、`d=I` 後再配置不可）・`a=q`（`OK` と `t=f` の `ENOTSUP`）・`t=f` 拒否後回復、Sixel ラスタ省略＋既定 VT340 色・`"2;1` 2 引数ラスタ・`#256` 拒否後回復を確認し、さらに採用済み Vue 実 Chromium で Sixel 出力による画像描画（`@xterm/addon-image` の非空描画／キャンバス画素確認またはブラウザー WS でのインライン画像受信）と実 PTY エコー（WS `framereceived`＋実行証拠ファイル）・`pageErrors == 0`・レガシー経路 `0` 件を確認する（条件待機のみ）。
- [x] AC4: `scripts/smoke_extra_image_protocols.mjs` を `.aidev/config.yml` `smokeCommands` に登録し、`./scripts/aidev smoke`（17/17 本）が全通過する。
- [x] AC5: `docs/web.md`・`docs/migration/progress.json`（`T13.01.extra-protocols` → `accepted`、残余段階とベースライン不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
