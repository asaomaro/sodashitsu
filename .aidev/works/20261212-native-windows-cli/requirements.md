# 要件定義: Windows ネイティブ配布 CLI（`sodactl.exe`）の実機起動・認証・終了の正式受入（T9.01.windows）

## 目的
`docs/migration/progress.json` の未受入段階 `T9.01.windows`（Windows の CLI を起動・認証して終了する: 配布物による実機の起動・認証・終了）について、Windows MSVC（`x86_64-pc-windows-msvc`）での `sodactl` ビルドを阻む `crates/sodactl/Cargo.toml` の feature 宣言漏れ（`sodashitsu-extension-host` の `registration` feature 明示）を最小修正し、実機 Windows 11 ホストの Rust 1.100.0 + MSVC ツールチェインでリリースビルドした配布アーカイブ（`sodashitsu-windows-x86_64-cli-<commit12>.zip`: `bin/sodactl.exe`・`manifest.json` SHA-256・`INSTALL.md`）を展開した上で、実機 Windows 11 上から `sodactl.exe` の起動・入力/未認証エラー境界・認証（`login` / `session`）・管理取得（`state`）・終了/ログアウト失効（`logout` → 後続 `session` exit `3`）を検証し、`docs/sodactl.md` へ Windows 配布 CLI の提供範囲と除外境界を明記して正式受入する。

## スコープ
- 対象:
  1. **Windows MSVC ビルド不具合の最小修正（`crates/sodactl/Cargo.toml`）**:
     - `crates/sodactl/Cargo.toml` の `sodashitsu-extension-host` 依存へ `features = ["registration"]` を明示する（Linux 側では `sodashitsu-extension-package` 経由の推移的 feature 統合で隠れていた欠落の修正。新規クレート追加・`Cargo.lock` 変更なし）。
     - 修正前に Windows MSVC ビルドが `E0433: cannot find registration in sodashitsu_extension_host` で失敗する負対照（既に観測済み）と、修正後に `cargo build --release --locked -p sodactl --bin sodactl` が成功する正例を確認する。
     - Linux 側の `cargo test --release --locked -p sodactl` および `rustfmt` / ビルド回帰がないことも確認する。
  2. **Windows CLI 配布アーカイブ生成スクリプト `scripts/package-windows-cli.py` および実機検証スクリプト `scripts/smoke_windows_cli.py` の作成・実行**:
     - `scripts/package-windows-cli.py`: 固定コミットのソースまたは `--prebuilt-exe` から `sodashitsu-windows-x86_64-cli-<commit12>.zip`（`bin/sodactl.exe`・`INSTALL.md`・`manifest.json` SHA-256/bytes/target=`x86_64-pc-windows-msvc`/rustc）を生成する。
     - `scripts/smoke_windows_cli.py`:
       - 隔離 `target/release/soda`（`umask 077`, `0700`, `SODA_*` 除去）を起動し、生成済み `.zip` を Windows 側一時フォルダ（`%TEMP%\soda-win-cli-*`、終了時削除）へ展開して `manifest.json` の全ファイル SHA-256・サイズおよび PE ヘッダ（`MZ`）を検証する。
       - 展開済み Windows 実機 `sodactl.exe`（`stdin=DEVNULL`）を直接実行し、以下をすべて確認する:
         - `--help` の正常起動・exit `0`
         - 不正引数・`SODA_SESSION` 未設定・非ループバック HTTP URL（`http://example.invalid:3000`）に対する exit `2`
         - 不正 43 文字 `SODA_SESSION` での未認証 `session` に対する exit `3`
         - `login --url <url>`（`SODA_TOKEN`）の exit `0`＋セッショントークン取得
         - `session --url <url>`（`SODA_SESSION`）の exit `0`＋`{"authenticated":true}`
         - `state --url <url>`（`SODA_SESSION`）の exit `0`＋単一行 JSON スナップショット取得
         - `logout --url <url>`（`SODA_SESSION`）の exit `0` と、ログアウト後の `session` が exit `3`（失効確認）になること
  3. **文書・スモーク・台帳同期**:
     - `docs/sodactl.md` に Windows x86_64 MSVC 配布 `sodactl.exe` の起動・認証・終了・終了コード（0/2/3）と除外境界（Windows ネイティブ `soda.exe` サーバー／TUI は別段階 `T9.02.windows`・`T9.03.windows`・`T9.04.windows`・`T11.01.windows` で扱う旨）を追記する。
     - `./scripts/aidev smoke`（17/17 本）が全通過することを確認する。
     - `docs/migration/progress.json`（`T9.01.windows` のみ `accepted`、残余 `T9.01.macos`・`T9.02.windows`〜`T9.04.windows` およびベースライン定義は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。
- 非対象（残差・非対応境界として明記）:
  - Windows ネイティブ TUI・メディア/質問/通知・管理操作全体（`T9.02.windows`・`T9.03.windows`・`T9.04.windows`）、Windows 製品全体配布（`T11.01.windows`〜`T11.03.windows`）、`T9.01.macos`（対象外: 実機なし）は `remaining` を維持する。
  - Node 初回移行・旧互換コードは持ち込まない。

## 受け入れ基準
- [x] AC1: `crates/sodactl/Cargo.toml` の最小修正（`sodashitsu-extension-host` に `features = ["registration"]` 明示、`Cargo.lock` 変更なし）により、修正前は Windows MSVC で `E0433` 失敗していた `cargo build --release --locked -p sodactl --bin sodactl` が Windows 11 ホスト（`x86_64-pc-windows-msvc`, Rust 1.100.0）で成功して `sodactl.exe` を生成し、かつ Linux 側の `cargo test --release --locked -p sodactl` も全通過する。
- [x] AC2: `scripts/package-windows-cli.py` が Windows CLI 配布アーカイブ（`sodashitsu-windows-x86_64-cli-<commit12>.zip`: `bin/sodactl.exe`, `INSTALL.md`, `manifest.json`）を生成でき、`scripts/smoke_windows_cli.py` が展開・SHA-256 検証および Windows 11 実機 `sodactl.exe` の起動（`--help`）・入力エラー（exit `2`: `SODA_SESSION` 未設定・非ループバック HTTP URL）・未認証（exit `3`: 不正 43 文字 `SODA_SESSION`）・認証（`login`/`session`）・状態取得（`state`）・終了/失効（`logout`→再 `session` exit `3`）をすべて通過する。
- [x] AC3: `docs/sodactl.md` に Windows x86_64 MSVC 配布 `sodactl.exe` の起動・認証・終了と除外境界を明記する。
- [x] AC4: `./scripts/aidev smoke`（17/17 本）が全通過する。
- [x] AC5: `docs/migration/progress.json`（`T9.01.windows` のみ `accepted`、残余 `T9.01.macos`・`T9.02.windows`〜`T9.04.windows` とベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
