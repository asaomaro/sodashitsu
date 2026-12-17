# Linux x86_64の基盤をインストールする

アーカイブはGNU Linux x86_64向けです。展開した `bin/soda` がサーバー、操作用TUI、組込みのVueを提供し、同じフォルダーの `bin/sodactl` で操作できます。基盤の起動にはRustやNode.jsの開発環境が不要です。Node製拡張、音声合成とデスクトップには各機能の個別の依存があります。

## 初めて起動する

アーカイブを展開して、展開先の絶対パスを使います。最初のペインが作業ディレクトリを保存するため、更新後も利用するプロジェクトへ移動してから起動します。

```sh
tar -xzf sodashitsu-linux-x86_64-コミット.tar.gz
export PATH="/absolute/sodashitsu-linux-x86_64-コミット/bin:$PATH"
soda_state="$HOME/.local/state/sodashitsu-rust"
cd /absolute/project
soda --state-dir "$soda_state"
```

起動時に表示されたURLをブラウザーで開けます。最初からサーバーを前面で起動する場合は、上と同じ状態を指定します。同じ状態ですでにサーバーが稼働している場合は、表示されたURLを利用します。

```sh
soda serve --state-dir "$soda_state"
```

最初の起動だけログイントークンが表示されます。ローカル用の既定はループバックの空きポートです。TUIと前面サーバーには同じ状態の絶対パスを指定します。 `manifest.json` にはビルド元コミット、対象、Rust版、同梱手順書のコミットと各ファイルのSHA-256が入っています。

## Rust版を更新する

1. 新しいアーカイブを別フォルダーへ展開します。前面の `soda serve` は起動した端末でCtrl+Cを押し、終了まで待ちます。TUIから起動したサーバーはTUIを閉じた後も稼働します。自分のプロセスを `ps -ww -u "$(id -un)" -o pid=,args=` で確認し、以前のbin/soda、`__serve-detached`、設定済みの `--state-dir` が一致したPIDだけへ `kill -TERM PID` を送り、プロセスの終了を確認します。
2. 新しい `bin` を使い、既存の状態を指定して起動します。CLIも同じ新しい `bin` のものを使います。
3. 起動に失敗したときはエラーを確認し、正常に保存された現行形式の状態を同じ引数で指定して、以前の `bin/soda` を起動できます。以前のバイナリを使うときは、その版が読み込める状態形式を確認してください。

## Cursorで会話や通知を要約する場合

Cursorの要約にはNode.js 22.13以上と任意のCursor SDK 1.3.1が必要です。アーカイブ内の `libexec/sodashitsu/cursor-summary/` で、利用者が次のコマンドを一度実行して依存を導入します。基盤の起動時や要約時に自動インストールは行いません。SDKとその依存本体はアーカイブに同梱しません。

```sh
cd /absolute/sodashitsu-linux-x86_64-コミット/libexec/sodashitsu/cursor-summary
npm ci --ignore-scripts
```

認証には `CURSOR_API_KEY` またはSDK専用の `~/.cursor/sdk/auth.json` を使います。通常のCursor CLIログインは自動流用しません。SDK未導入・認証なしの場合は、その要約実行先を利用できないと表示します。他の機能は利用できます。要約にはモデルを明示的に選びます。モデル候補の取得に用いる `cursor-agent --list-models` と、SDKによる要約生成は別の処理です。

## ソースからアーカイブを作る

GNU Linux x86_64の開発環境で、Git、Python 3.12以上、リポジトリが指定するRustを用意します。

```sh
python3 scripts/package-linux.py /absolute/package-output
```

既定はHEADです。別の固定コミットを使う場合は `--revision COMMIT` を指定します。Gitから書き出した固定ソースでRustをリリースビルドします。同梱の利用手順書は配布スクリプト側のHEADから読みます。アーカイブの互換性はビルド環境のGNU libcとシステムライブラリに依存します。

## 全配布要素（拡張・音声・デスクトップ含む）アーカイブ

コア（`bin/soda`・`bin/sodactl`・`libexec/sodashitsu/cursor-summary/`）に加えてデスクトップ実行ファイルと音声合成資産をまとめた全配布アーカイブは、`--full` で生成できます（既定のコアアーカイブ形式は変わりません）。固定 release バイナリーを再利用する場合は `--prebuilt-dir target/release` を指定します。

```sh
python3 scripts/package-linux.py /absolute/package-output --full
# 固定 release バイナリーを再利用する場合:
python3 scripts/package-linux.py /absolute/package-output --full --prebuilt-dir target/release
```

生成物 `sodashitsu-linux-x86_64-full-コミット.tar.gz` には以下を同梱し、`manifest.json`（`"bundle": "full"`）へ全ファイルのバイト数と SHA-256 を記録します。
- `bin/soda`, `bin/sodactl`, `bin/soda-desktop-assistant`, `bin/soda-desktop-webview`（`0755`）
- `libexec/sodashitsu/cursor-summary/`（`0644`）
- `share/sodashitsu/voice-core/`（固定 Python 音声ワーカー資産、`0644`）
- `INSTALL.md`, `manifest.json`（`0644`）

### WSL2 + WSLg での機能別提供水準

| 機能領域 | 提供水準（WSL2 + WSLg） | 主な前提・非対応境界 |
| --- | --- | --- |
| コア（`soda` / `sodactl` / 組込み Vue / PTY） | 対応（実機検証済み） | 隔離 `0700` 状態、未認証 `401`、通常更新・障害復旧で状態保持 |
| 拡張（Rust / Node.js JS） | 対応（実機検証済み） | プロジェクト承認後に起動、v1→v2 更新・復旧後も承認状態と再稼働を保持 |
| 音声合成・再生（`soda voice`） | 対応（実機検証済み） | 同梱 `share/sodashitsu/voice-core/`＋VOICEVOX CORE 0.17.1＋`aplay`＋WSLg `PULSE_SERVER`（PipeWire/ALSA `default`/`pipewire`/`null`）。WSL1・WSLg 非搭載・物理スピーカー自動鳴動は対象外 |
| ネイティブ GTK デスクトップ（`soda-desktop-assistant`） | 対応（実機検証済み） | WSLg XWayland `GDK_BACKEND=x11`（`DISPLAY=:0`）、`$XDG_CONFIG_HOME/sodashitsu/desktop.json` を更新・復旧で保持。WSLg ネイティブ Wayland（`GDK_BACKEND=wayland`）非対応 |
| WebView 専用窓（`soda-desktop-webview`） | 対応（実機検証済み） | WSLg XWayland `GDK_BACKEND=x11`、`xclip` 画像貼り付け・拡張メインアプリ・正常閉鎖（exit 0＋WebKit 子プロセス回収）。WSLg ネイティブ Wayland 非対応 |

### 全配布アーカイブの通常更新と障害復旧

1. **通常更新**: 新版フルアーカイブを別フォルダーへ展開し、旧版 `bin/soda` を `SIGTERM` で停止後、同一の `--state-dir` と `$XDG_CONFIG_HOME` で新版 `bin/soda` を起動します。既存セッション・ワークスペース UUID・承認済み拡張・デスクトップ設定（`desktop.json`）が引き継がれ、新版の `bin/sodactl`・`bin/soda-desktop-assistant`・`bin/soda-desktop-webview`・`share/sodashitsu/voice-core/` をそのまま利用できます。
2. **障害復旧**: ポート競合や設定不備などで起動が非 0 終了した場合でも、保存済み状態ディレクトリ（`session`・`auth`・承認済み拡張台帳等）は書き換えられません。原因を解消したうえで同一 `--state-dir` を指定して再起動すると、ワークスペース・承認済み拡張・デスクトップ設定を含めて復旧します。

### 非 WSL ネイティブ Linux（GitHub Actions `ubuntu-latest` / Ubuntu 24.04 x86_64 GNU）検証結果（2026-12-17）

- **実行環境**: GitHub-hosted `ubuntu-latest`（非 WSL カーネル確認済み：`WSL_DISTRO_NAME`/`WSL_INTEROP` 未設定、`/proc/version` に `microsoft`/`wsl` 非含有）。
- **コア配布（`T11.01.linux-core`、実行 `50070502887`）**: 実 2 版（v1 `c4a7598f` → v2 `8ace8e1d`、異なる `bin/soda` バイナリ SHA-256）を `scripts/package-linux.py` で生成し、`scripts/smoke_linux_release.py`（隔離 `unshare` namespace）で新規導入・組込み Vue・CLI 認証・実 PTY・通常再起動・失敗更新時の状態不変＆復旧・別版更新・2 実 TTY 共有・既定起動の 8/8 全項目 PASS。
- **全配布・導入・更新・復旧（`T11.01.linux-full` / `T11.03.linux-native`、実行 `50070502887`）**: `scripts/package-linux.py --full` の v1/v2 アーカイブ（`bin/soda`, `bin/sodactl`, `bin/soda-desktop-assistant`, `bin/soda-desktop-webview`, `libexec/sodashitsu/cursor-summary/`, `share/sodashitsu/voice-core/`）を `scripts/smoke_linux_native_release.py`（`Xvfb` + `dbus-run-session` + AT-SPI）で検証。未認証 401・`sodactl`・実 PTY・Node.js JS 拡張承認＆稼働・GTK3 設定窓（`操舵室の設定`）＆WebKitGTK WebView（`操舵室 WebView` + WebKit 子プロセス回収）・v1→v2 通常更新（セッション／UUID／承認拡張／`desktop.json` 保持）・ポート競合起動失敗時の全状態ファイル SHA-256 不変＆復旧が全項目 PASS（VOICEVOX CORE ランタイム本体は CI 未導入のためアセット同梱・権限・SHA-256 照合までとし、実音声合成は WSL2 実機検証と区別）。
