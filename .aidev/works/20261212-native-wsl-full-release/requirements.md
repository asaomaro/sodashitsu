# 要件定義: WSL2 + WSLg 向け全配布要素（拡張・音声・デスクトップ含む）の配布・新規導入・更新・復旧の正式受入（T11.01.wsl-full / T11.03.wsl-full）

## 目的
`docs/migration/progress.json` の未受入段階 `T11.01.wsl-full`（WSL で拡張・音声・デスクトップを含む配布を使う: コア以外の利用シナリオを実機検証し、機能別に提供水準を記録）および `T11.03.wsl-full`（WSL で全配布要素を含め新規導入・更新・復旧する: 拡張、音声、デスクトップ等の提供範囲で検証）について、既存のコア配布スクリプト `scripts/package-linux.py` へ既定動作を壊さない `--full`（および固定 release バイナリー再利用用 `--prebuilt-dir`）拡張を追加して全配布アーカイブ（`bin/soda`・`bin/sodactl`・`bin/soda-desktop-assistant`・`bin/soda-desktop-webview`・`libexec/sodashitsu/cursor-summary/`・`share/sodashitsu/voice-core/`・`INSTALL.md`・`manifest.json`）を生成し、実機 WSL2 + WSLg 環境上で展開済み 2 版アーカイブを用いた新規導入・全機能（コア/拡張/音声/デスクトップ）利用・通常更新（v1→v2 での状態・承認済み拡張・デスクトップ設定保持と旧 PTY 終了）・起動障害復旧（状態保全と復旧）を検証し、`docs/linux-release.md` へ全配布要素と機能別提供水準を明記して正式受入する。

## スコープ
- 対象:
  1. **`scripts/package-linux.py` の `--full` / `--prebuilt-dir` 拡張（既定コア動作は完全不変）**:
     - 引数未指定時（既定）は従来のコア配布アーカイブ（`bin/soda`・`bin/sodactl`・`libexec/sodashitsu/cursor-summary/`・`INSTALL.md`・`manifest.json`、`sodashitsu-linux-x86_64-<commit12>.tar.gz`）を従来通り生成し、既存の `scripts/smoke_linux_release.py` と完全互換を維持する。
     - `--full` 指定時は、さらに `bin/soda-desktop-assistant`、`bin/soda-desktop-webview`、および `share/sodashitsu/voice-core/`（`crates/server/assets/voice-core/` 配下の全固定 Python 資産）を同梱し、`sodashitsu-linux-x86_64-full-<commit12>.tar.gz` と全ファイル SHA-256／サイズ記載の `manifest.json`（`bundle: "full"`）を生成する。
     - `--prebuilt-dir <dir>` 指定時は、固定 release バイナリー群（`soda`, `sodactl`, および `--full` 時は `soda-desktop-assistant`, `soda-desktop-webview`）を再ビルドせず取り込む（`rustc -vV` と SHA-256 を `manifest.json` へ記録）。
  2. **WSL2 + WSLg 全配布アーカイブの新規導入・機能別利用・通常更新・障害復旧 E2E スクリプト `scripts/smoke_wsl_full_release.py` の作成・実行**（実 `WSL_INTEROP`/`WSL_DISTRO_NAME`、`DISPLAY=:0`、`PULSE_SERVER=unix:/mnt/wslg/PulseServer`、`GDK_BACKEND=x11`、`NO_AT_BRIDGE=0`、隔離 `0700`/`0600`、`umask 077`、`SODA_*` 除去）:
     - **アーカイブ検証**: `scripts/package-linux.py --full --prebuilt-dir target/release` で異なる 2 リビジョン（例: `HEAD~1` を v1、`HEAD` を v2）の 2 つのフルアーカイブを生成・展開し、全ファイルの `manifest.json` SHA-256・サイズ、および `bin/*` の実行権限（`0755`）・その他ファイル（`libexec/`・`share/`・`INSTALL.md`・`manifest.json`）の非実行権限（`0644`）を検証する。あわせて既定コアモード（`--prebuilt-dir target/release` のみ、`--full` なし）で生成したコアアーカイブが既存の `scripts/smoke_linux_release.py` の `extract()` 形式検証を通過することを確認する。
     - **新規導入・全機能利用（v1、`T11.01.wsl-full` + `T11.03.wsl-full` 新規導入）**:
       - 展開済み v1 の `bin/soda` を隔離状態ディレクトリで起動し、未認証 `POST /api/v1/workspaces` の HTTP `401` を確認。
       - 展開済み v1 の `bin/sodactl` で認証・状態取得し、ワークスペース＋実 bash PTY を作成してコマンド実行を確認。
       - **拡張**: 隔離プロジェクトへ Node.js JS 拡張（`packages/extension-sdk/examples/app.mjs`）を登録→承認前 `pending`＆`run_id is None` 確認→承認して `run_id` 発行を確認。
       - **音声**: 展開済み v1 の `bin/soda voice speak --device null` へ展開済み `share/sodashitsu/voice-core` と導入済み VOICEVOX CORE 0.17.1 を渡して exit `0` を確認。
       - **デスクトップ（WSLg `DISPLAY=:0`）**: 展開済み v1 の `bin/soda-desktop-assistant settings`（`"操舵室の設定"`）および `bin/soda-desktop-webview --url <URL>`（`"操舵室 WebView"`）を実機 WSLg `DISPLAY=:0` で起動し、AT-SPI 観測・`"閉じる"` による exit `0`・WebKit 子プロセス全回収を確認。また隔離 `XDG_CONFIG_HOME/sodashitsu/desktop.json` を作成してデスクトップ設定ファイル保持の基準とする。
     - **通常更新・再起動（v1 → v2、`T11.03.wsl-full` 通常更新）**:
       - v1 の `bin/soda` を `SIGTERM` で正常停止（旧 PTY 終了確認）し、展開済み v2 の `bin/soda` を同一の隔離状態・`HOME`/`XDG_*` で起動する。
       - v2 の `bin/sodactl` で既存セッション／ワークスペース UUID 保持を確認し、v1 で承認済みだった拡張（`approval == "approved"`・`run_id` 再起動稼働）および隔離デスクトップ設定が保持されていること、さらに v2 の `bin/soda-desktop-webview`・`bin/soda voice speak --device null` が正常動作し新実 PTY でコマンド実行できることを確認する。
     - **起動障害復旧（`T11.03.wsl-full` 障害復旧）**:
       - v2 の `bin/soda` を停止し、不正状態／起動失敗（例: 破損した不正 `version` の状態ではなく、読み取り専用・使用中ポートまたは破損設定ファイルによる起動失敗を再現しつつ現行保存 `session`/`auth`/承認済み拡張状態が一切書き換えられないこと、具体的には既に占有中のループバックポートへ `--listen` 指定して `bin/soda serve` が非 0 終了すること）で起動失敗させ、状態ファイルの SHA-256 が不変であることを確認する。
       - その直後に同一の保存状態・通常ポートで v2（または v1）の `bin/soda` を再起動し、既存ワークスペース UUID・承認済み拡張（`run_id` 稼働）・デスクトップ設定・新規実 PTY がすべて正常復旧することを確認する。
  3. **文書・スモーク・台帳同期**:
     - `docs/linux-release.md` に全配布アーカイブ（`--full`）の構成要素、WSL2 + WSLg での機能別提供水準表（コア / Node.js・Rust 拡張 / VOICEVOX 音声 / ネイティブ GTK デスクトップ / WebKitGTK WebView、および非対応境界: WSLg Wayland・WSL1・物理スピーカー自動鳴動等）、および全配布要素を含む更新・復旧手順を追記する。
     - `./scripts/aidev smoke`（17/17 本）が全通過することを確認する。
     - `docs/migration/progress.json`（`T11.01.wsl-full` と `T11.03.wsl-full` のみ `accepted`、残余 `T11.01.*`/`T11.02.*`/`T11.03.*` およびベースライン定義は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。
- 非対象（残差・非対応境界として明記）:
  - `T11.01.linux-core`・`T11.01.linux-full`・`T11.01.windows`・`T11.01.macos`、`T11.02.wsl-full`・`T11.02.linux-native`・`T11.02.windows`・`T11.02.macos`、`T11.03.linux-native`・`T11.03.windows`・`T11.03.macos` は `remaining` を維持する。
  - Node 初回移行・旧互換コードは持ち込まない。製品 Rust バイナリーの再ビルドは不具合発覚時のみとする。

## 受け入れ基準
- [x] AC1: `scripts/package-linux.py` が既定コア動作を保ったまま `--full`・`--prebuilt-dir` で全配布アーカイブ（`bin/{soda,sodactl,soda-desktop-assistant,soda-desktop-webview}`・`libexec/sodashitsu/cursor-summary/`・`share/sodashitsu/voice-core/`・`INSTALL.md`・`manifest.json`）を生成できる。
- [x] AC2: 実機 WSL2 + WSLg（実 `WSL_INTEROP`/`WSL_DISTRO_NAME`, `DISPLAY=:0`, `PULSE_SERVER=unix:/mnt/wslg/PulseServer`, `GDK_BACKEND=x11`, `NO_AT_BRIDGE=0`, 隔離 `0700`/`0600`, `umask 077`）上で `scripts/smoke_wsl_full_release.py` が成功し、2 版フルアーカイブの `manifest.json` SHA-256 検証、新規導入（未認証 401・コア `soda`/`sodactl`/実 PTY・Node.js 拡張承認稼働・同梱 `voice-core` 実 VOICEVOX 再生・WSLg 実機 `soda-desktop-assistant`＆`soda-desktop-webview` 起動＆`"閉じる"` exit `0`/WebKit 子プロセス回収）、v1→v2 通常更新（旧 PTY 終了・ワークスペース UUID/承認済み拡張/デスクトップ設定保持・v2 での全経路動作）、および起動障害復旧（起動失敗時の状態 SHA-256 不変・同一状態での完全復旧）をすべて確認できる（条件待機のみ）。
- [x] AC3: `docs/linux-release.md` に全配布アーカイブ（`--full`）の構成・WSL2 + WSLg の機能別提供水準（非対応境界含む）・更新/復旧手順を明記する。
- [x] AC4: `./scripts/aidev smoke`（17/17 本）が全通過し、かつ `scripts/package-linux.py` 既定コアモード生成物が `scripts/smoke_linux_release.py` の `extract()` 形式検証を通過する。
- [x] AC5: `docs/migration/progress.json`（`T11.01.wsl-full` と `T11.03.wsl-full` のみ `accepted`、残余 `T11.01.*`/`T11.02.*`/`T11.03.*` とベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
