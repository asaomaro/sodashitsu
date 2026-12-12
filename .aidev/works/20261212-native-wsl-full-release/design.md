# 仕様策定: WSL2 + WSLg 向け全配布要素の配布・新規導入・更新・復旧の正式受入（T11.01.wsl-full / T11.03.wsl-full）

## 1. `scripts/package-linux.py` 拡張設計（AC1・AC4）
- **既定動作（完全互換）**:
  - `--full` 未指定時は従来通り `PROGRAMS = ("soda", "sodactl")`・`libexec/sodashitsu/cursor-summary/`・`INSTALL.md`・`manifest.json` を `sodashitsu-linux-x86_64-<commit12>.tar.gz` へ出力する（`manifest.json` のキー集合も不変とし、`scripts/smoke_linux_release.py` の `extract()` と完全互換を維持する）。
- **`--full` モード**:
  - 同梱バイナリーを `FULL_PROGRAMS = ("soda", "sodactl", "soda-desktop-assistant", "soda-desktop-webview")` とし、アーカイブ名を `sodashitsu-linux-x86_64-full-<commit12>.tar.gz` とする。
  - さらに固定ソースの `crates/server/assets/voice-core/` 配下の全ファイル（`__pycache__` 除外、相対パス昇順）を `share/sodashitsu/voice-core/<relpath>` としてモード `0644` で同梱する。
  - `manifest.json` に `"bundle": "full"` を追加し、`files` へ `bin/*`（`0755`）・`libexec/sodashitsu/cursor-summary/*`（`0644`）・`share/sodashitsu/voice-core/*`（`0644`）・`INSTALL.md`（`0644`）すべての `bytes` と `sha256` を記録する。
  - ソースからビルドする場合は、`cargo build --release --locked --target x86_64-unknown-linux-gnu ... -p sodashitsu-server -p sodactl --bins` に加え、`-p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` および `-p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview` をビルドする。
- **`--prebuilt-dir <dir>` オプション**:
  - 指定時は、`cargo build` をスキップし、`<dir>` から対象バイナリー群を読み込む（`rustc -vV` の先頭行を `rustc` メタデータへ記録）。固定 release バイナリー（`target/release`）の再ビルドなしで高速・決定論的にアーカイブを生成できる。

## 2. 全配布アーカイブ WSL2 + WSLg 実機 E2E（`scripts/smoke_wsl_full_release.py` / AC2・AC4）
- **前提・隔離**:
  - `os.umask(0o077)`、一時ルート・`HOME`・`XDG_CONFIG_HOME`・`XDG_STATE_HOME`・`XDG_DATA_HOME`・`state`・`project` はすべて `0o700`、`.soda/extensions.json` は `0o600`、`SODA_*` を除去。
  - 実機 WSL2 + WSLg 証明: `WSL_INTEROP`/`WSL_DISTRO_NAME`、`DISPLAY=:N`、`PULSE_SERVER` の UNIX ソケット存在（`unix:` 除去後 `Path.is_socket()`）を確認。`GDK_BACKEND=x11`・`NO_AT_BRIDGE=0` を固定。
  - 待機はすべて条件待機（`until` / `screen.observe`）とし、固定 sleep 判定は行わない。
- **検証ステップ**:
  1. **アーカイブ生成・検証**:
     - 既定コアモード（`python3 scripts/package-linux.py <out> --revision HEAD --prebuilt-dir target/release`）で生成したコアアーカイブに対し、`scripts/smoke_linux_release.py` の `extract()` を呼び出して完全互換を確認する（AC4）。
     - `--full --prebuilt-dir target/release` で `HEAD~1`（v1）および `HEAD`（v2）の 2 つのフルアーカイブを生成・展開し、双方の `manifest.json`（`bundle == "full"`, `sourceCommit`, 全ファイル `bytes` / `sha256`）および tar メンバー権限（`bin/*` は `0755`、その他は `0644`）を検証する。
  2. **新規導入・全機能利用（v1）**:
     - 展開済み v1 の `bin/soda serve --state-dir <state> --listen 127.0.0.1:0` を起動し、未認証 `POST /api/v1/workspaces` → HTTP `401` を確認。
     - 展開済み v1 の `bin/sodactl login`/`session`/`state` で認証・状態取得を確認し、ワークスペース＋実 bash PTY（`workspace_id`, `pane_id`, `run_id`）を作成してコマンド実行（マーカーファイル生成）を確認。
     - **拡張**: 隔離 git プロジェクトへ Node.js JS 拡張（`packages/extension-sdk/examples/app.mjs`）を配置し、`apps/change` (`set_project`) + `POST /api/v1/extensions/reload` で登録。承認前は `decision == "pending"` かつ `run_id is None` を確認し、承認（`kind: "approve"`）後に `run_id` 発行を確認。
     - **音声**: 展開済み v1 の `bin/soda voice speak --device null` へ展開済み `share/sodashitsu/voice-core`（`--assets-dir`）＋導入済み VOICEVOX CORE 0.17.1＋解決済み `aplay`（`PATH` 先頭注入、`ALSA_CONFIG_PATH` 除去）を渡して exit `0`・`stdout` 空を確認。
     - **デスクトップ（実機 WSLg `DISPLAY=:0`）**: 展開済み v1 の `bin/soda-desktop-assistant settings`（`"操舵室の設定"`・`"閉じる"` exit `0`）および `bin/soda-desktop-webview --url <v1_url>`（`"操舵室 WebView"`・`"ログイン"`・`"閉じる"`・WebKit 子プロセス観測→`"閉じる"` exit `0`・WebKit 子プロセス全回収）を確認。隔離 `XDG_CONFIG_HOME/sodashitsu/desktop.json` を書き出して設定保持の基準とする。
  3. **通常更新・再起動（v1 → v2）**:
     - v1 の `bin/soda` を `SIGTERM` で正常停止（exit 確認、旧 PTY 終了確認）する。
     - 展開済み v2 の `bin/soda serve --state-dir <同一state> --listen 127.0.0.1:0` を同一隔離環境で起動する。
     - 展開済み v2 の `bin/sodactl` で v1 発行済みセッションが有効かつ既存 `workspace_id` が保持されていることを確認する。
     - v1 で承認済みだった拡張が v2 でも `approval == "approved"` かつ稼働中（`run_id is not None`）であり、隔離 `XDG_CONFIG_HOME/sodashitsu/desktop.json` の内容が不変に保持され、v2 の `bin/soda voice speak --device null`・v2 の `bin/soda-desktop-webview --url <v2_url>`（WSLg 起動→`"閉じる"` exit `0`＋WebKit 子プロセス全回収）・v2 上の新実 PTY コマンド実行がすべて成功することを確認する。
  4. **起動障害復旧**:
     - v2 の `bin/soda` を `SIGTERM` で正常停止し、状態ディレクトリ配下の全ファイル（`session`・`auth`・承認済み拡張台帳等）の SHA-256 スナップショットを取得する。
     - ローカル TCP ソケットでループバック空きポートを占有した状態で、その占有ポートへ `--listen 127.0.0.1:<occupied>` を指定して v2 の `bin/soda serve` を起動し、非 `0` 終了（起動障害）することを確認する。
     - 起動失敗直後の状態ディレクトリ全ファイルの SHA-256 が起動失敗前と完全一致（不変）であることを確認する。
     - 占有ソケットを閉じた後、同一状態・空きポート（`127.0.0.1:0`）で v2 の `bin/soda serve` を再起動し、既存 `workspace_id`・承認済み拡張（`run_id` 稼働）・隔離デスクトップ設定・新規実 PTY コマンド実行がすべて復旧することを確認する。

## 3. ドキュメント・スモーク・台帳更新（AC3・AC4・AC5）
- `docs/linux-release.md`: 全配布アーカイブ（`--full` / `--prebuilt-dir`）の同梱内容、WSL2 + WSLg での機能別提供水準（コア / Node.js・Rust 拡張 / VOICEVOX 音声 / ネイティブ GTK デスクトップ / WebKitGTK WebView、および非対応境界: WSLg Wayland・WSL1・物理スピーカー自動鳴動除外）、および全配布要素を含む通常更新・障害復旧手順を追記する。
- `./scripts/aidev smoke`（17/17 本）を実行して退行なしを確認する。
- `docs/migration/progress.json`（`T11.01.wsl-full` と `T11.03.wsl-full` のみ `accepted`、`note`・重み・残余 `T11.01.*`/`T11.02.*`/`T11.03.*` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。

## AC 対応
- AC1: `scripts/package-linux.py` への `--full`・`--prebuilt-dir` 追加（既定コア互換不変）
- AC2: `scripts/smoke_wsl_full_release.py` の実機 WSL2 + WSLg 実行（2 版フルアーカイブ検証・新規導入全機能・v1→v2 通常更新・起動障害復旧）
- AC3: `docs/linux-release.md` への全配布アーカイブ構成・WSL2 + WSLg 機能別提供水準・更新/復旧手順の追記
- AC4: `./scripts/aidev smoke`（17/17 本）全通過および既定コア生成物の `scripts/smoke_linux_release.py::extract()` 形式検証通過
- AC5: `docs/migration/progress.{json,md}`・親 `tasks.md` 同期と `python3 scripts/migration-progress.py --check --previous` 通過
