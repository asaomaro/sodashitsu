# 仕様策定: Windows ネイティブ配布 CLI（`sodactl.exe`）の実機起動・認証・終了の正式受入（T9.01.windows）

## 1. 製品最小修正（AC1）
- `crates/sodactl/Cargo.toml` の 14 行目:
  - 変更前: `sodashitsu-extension-host.workspace = true`
  - 変更後: `sodashitsu-extension-host = { workspace = true, features = ["registration"] }`
- `crates/sodactl/src/ext.rs:90` が `sodashitsu_extension_host::registration::identifier(id)` を OS 非依存で参照しているにもかかわらず、`registration` feature の宣言が漏れていた不具合の修正。`Cargo.lock` の変更・新規クレート追加は不要。
- **負対照→正例**:
  - 負対照（修正前 `HEAD` `3a058241`）: Windows 11 ホスト上の `cargo build --release --locked -p sodactl --bin sodactl` が `error[E0433]: cannot find 'registration' in 'sodashitsu_extension_host'` で失敗（実測済み）。
  - 正例（修正後）: Windows 11 ホスト（`x86_64-pc-windows-msvc`, Rust 1.100.0）で `cargo build --release --locked -p sodactl --bin sodactl` が成功して PE 実行ファイル `sodactl.exe` を生成し、かつ Linux 側で `cargo test --release --locked -p sodactl` が全通過することを確認する。

## 2. Windows CLI 配布アーカイブ生成（`scripts/package-windows-cli.py` / AC2）
- 引数: `output_directory`、`--revision`（既定 `HEAD`）、`--prebuilt-exe <path>`（Windows ビルド済み `sodactl.exe` パス、任意）。
- 出力アーカイブ: `sodashitsu-windows-x86_64-cli-<commit12>.zip`
- 同梱ファイル（ZIP 内ルート `sodashitsu-windows-x86_64-cli-<commit12>/`）:
  - `bin/sodactl.exe`（PE マジック `b"MZ"` 検証）
  - `INSTALL.md`（`git show <HEAD>:docs/sodactl.md`）
  - `manifest.json`（`sourceCommit`, `target: "x86_64-pc-windows-msvc"`, `profile: "release"`, `rustc`, `instructionsCommit`, `files: { "bin/sodactl.exe": { bytes, sha256 }, "INSTALL.md": { bytes, sha256 } }`）
- `--prebuilt-exe` 未指定かつ Windows 環境で実行された場合は `cargo build --release --locked -p sodactl --bin sodactl` を実行して `sodactl.exe` を生成する。`--prebuilt-exe` 指定時は指定 PE 実行ファイルと Windows `rustc.exe -vV` の先頭行（未取得時は `--rustc` 指定）を取り込む。

## 3. Windows 11 実機検証スクリプト（`scripts/smoke_windows_cli.py` / AC2）
- **隔離環境**:
  - `os.umask(0o077)`、隔離 `state`/`HOME`/`XDG_*`（`0o700`）、`SODA_*` 除去で `target/release/soda serve --state-dir <state> --listen 127.0.0.1:0` を起動。
  - Windows 側展開先は `%TEMP%\soda-win-cli-<rand>`（WSL 側からは `wslpath` 経由で解決）。`finally` ブロックで Windows 側一時展開先の削除および隔離 `soda serve` プロセスの確実な停止（`SIGTERM`→`wait`→必要時 `SIGKILL`）を必ず実行する。
- **検証項目**:
  1. `scripts/package-windows-cli.py` で `.zip` を生成し、Windows 一時ディレクトリへ展開して `manifest.json` の全ファイル `bytes`/`sha256` および `bin/sodactl.exe` の `b"MZ"` ヘッダを検証する。
  2. 展開済み Windows `sodactl.exe` を直接実行（`stdin=subprocess.DEVNULL`、親の `SODA_*` と既存 `WSLENV` を除去・上書きし、Windows 側へ引き渡す環境変数のみパス変換フラグなしで `WSLENV=SODA_TOKEN/w` または `WSLENV=SODA_SESSION/w` として明示設定）し、以下を確認:
     - `sodactl.exe --help` → exit `0`（`stdout` 非空）
     - 入力エラー（exit `2`、`stdout == ""` かつ `stderr` が単一行 JSON）:
       - `SODA_SESSION` 未設定での `sodactl.exe session --url <url>` → exit `2`
       - 非ループバック HTTP URL（`sodactl.exe session --url http://example.invalid:3000` + 構文上有効な 43 文字 `SODA_SESSION="A"*43`、`WSLENV=SODA_SESSION/w`）→ exit `2`（`stderr` JSON に `https`/`loopback`/`url` 拒否理由）
     - 未認証エラー（exit `3`、`stdout == ""` かつ `stderr` が単一行 JSON）:
       - 不正 43 文字 `SODA_SESSION="A"*43`（`WSLENV=SODA_SESSION/w`）での `sodactl.exe session --url <url>` → exit `3`
     - `sodactl.exe login --url <url>`（`SODA_TOKEN` + `WSLENV=SODA_TOKEN/w`）→ exit `0`・`stderr == ""`・1 行 43 文字セッショントークン取得
     - `sodactl.exe session --url <url>`（`SODA_SESSION` + `WSLENV=SODA_SESSION/w`）→ exit `0`・`stderr == ""`・単一行 JSON `{"authenticated": true}`
     - `sodactl.exe state --url <url>`（`SODA_SESSION` + `WSLENV=SODA_SESSION/w`）→ exit `0`・`stderr == ""`・単一行 JSON（`snapshot` キー存在）
     - `sodactl.exe logout --url <url>`（`SODA_SESSION` + `WSLENV=SODA_SESSION/w`）→ exit `0`・`stderr == ""`・単一行 JSON `{"authenticated": false}`
     - ログアウト後の `sodactl.exe session --url <url>`（同一 `SODA_SESSION` + `WSLENV=SODA_SESSION/w`）→ exit `3`・`stdout == ""`・`stderr` 単一行 JSON（失効確認）

## 4. ドキュメント・スモーク・台帳更新（AC3・AC4・AC5）
- `docs/sodactl.md`: Windows x86_64 MSVC 配布 `sodactl.exe` の配布アーカイブ構成・起動・認証（`login`/`session`/`state`）・終了（`logout`）・終了コード（0/2/3）および除外境界（Windows ネイティブ `soda.exe` サーバー／TUI・管理操作全体・製品全体配布は `T9.02.windows`〜`T9.04.windows`・`T11.01.windows`〜`T11.03.windows`、macOS は `T9.01.macos`）を追記する。
- `./scripts/aidev smoke`（17/17 本）を実行して退行なしを確認する。
- `docs/migration/progress.json`（`T9.01.windows` のみ `status: "accepted"`・`evidence`・`progressNote` を更新し、`baseline` 定義および全行・全段階の `title`・`note`・`weight`、ならびに残余 `T9.01.macos`・`T9.02.windows`〜`T9.04.windows`・`T11.01.windows`〜`T11.03.windows` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。

## AC 対応
- AC1: `crates/sodactl/Cargo.toml` 最小修正（負対照 `E0433`→正例 Windows MSVC `sodactl.exe` ビルド成功＋Linux `cargo test --release --locked -p sodactl` 全通過）
- AC2: `scripts/package-windows-cli.py` の `.zip` 配布物生成および `scripts/smoke_windows_cli.py` の Windows 11 実機展開・SHA-256 検証・起動/エラー(2/3)/認証/状態取得/ログアウト失効確認
- AC3: `docs/sodactl.md` への Windows x86_64 MSVC 配布 `sodactl.exe` 提供範囲・除外境界の追記
- AC4: `./scripts/aidev smoke`（17/17 本）全通過
- AC5: `docs/migration/progress.{json,md}`・親 `tasks.md` 同期と `python3 scripts/migration-progress.py --check --previous` 通過
