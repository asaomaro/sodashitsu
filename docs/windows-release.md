# Windows 11 向け配布・導入・更新・復旧ガイド

本ドキュメントは、Windows 11（`x86_64-pc-windows-msvc`）向けネイティブ配布アーカイブ `sodashitsu-windows-x86_64-<commit12>.zip` の構成、機能別提供水準、および新規導入・通常更新・障害復旧・アンインストール手順を定めます。

## 配布アーカイブ構成

`scripts/package-windows.py` により生成されるアーカイブには以下が同梱されます。

| パス | 内容 |
| --- | --- |
| `bin/sodactl.exe` | 外部管理 CLI（認証・セッション・状態照会・ワークスペース／ペイン操作等） |
| `bin/soda-desktop-webview.exe` | Microsoft Edge WebView2 ベースの通常・専用・拡張専用窓 |
| `bin/soda-desktop-screenshot.exe` | Win32 ネイティブ画面取得ツール（ログイン不要・1 回限定・既存保護保存） |
| `INSTALL.md` | 本ドキュメントの配布スナップショット |
| `manifest.json` | 対象コミット・ターゲット・`rustc` 版・全ファイルのバイト数および SHA-256 |

### パッケージ生成コマンド例

```sh
python3 scripts/package-windows.py <出力ディレクトリ> --prebuilt-dir <Windows release バイナリー配置先>
```

既存ファイルと同一パスのアーカイブは上書きせずエラーで終了します。

## 機能別提供水準（Windows 11）

| 機能領域 | Windows 11 での提供水準 | 備考・前提 |
| --- | --- | --- |
| CLI 認証・セッション・状態・管理操作（一覧・ワークスペース／グループ整理・グラフ・権限分離・失効） | 対応（`bin/sodactl.exe` + `soda-tui.exe`） | 接続先サーバー（`soda serve`）は Linux / WSL2 側ループバックまたは保護経路で稼働。リモート HTTP 管理コマンド（`state`, `workspace`, `workspace organize`, `ext list`, `machine list`, `agent list`, `agent integrations --json`, `graph show --json`, `login/session/logout`）と `soda-tui.exe` 連携に対応。Linux 専用コマンド（`work mcp`, `pane --current`, ローカルホスト専用 `work file/skill/git/exec`, `preview`, `ask`, `display`, `plugin`）および `T9.04.macos` は別範囲 |
| 通常・専用 WebView（日本語 IME・画像貼付・OSC 1337・資格分離） | 対応（`bin/soda-desktop-webview.exe`） | Microsoft Edge WebView2 Runtime が必要。インプライベート境界・DevTools 無効 |
| 拡張専用窓（Rust 拡張・Node.js JS 拡張の承認・操作・失効） | 対応（`bin/soda-desktop-webview.exe`） | サンドボックス iframe での実ポインター操作・再ログイン状態維持・旧 run 拒否に対応 |
| ネイティブ画面取得（モニター選択・プレビュー・非上書き PNG 保存） | 対応（`bin/soda-desktop-screenshot.exe`） | `WDA_EXCLUDEFROMCAPTURE` による自窓非混入、30 秒期限、8192px / 8 MiB 上限 |
| OS 音声合成（SAPI 音声一覧・実オーディオデバイス読み上げ・即時停止・非上書き WAV 出力） | 対応（`soda-desktop-speech.exe`） | `cargo build --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-speech`（`x86_64-pc-windows-msvc`）。Windows 11 実機 SAPI（`Microsoft Haruka Desktop` / `Microsoft Zira Desktop`）、標準入力 `stop` による即時停止（残留子プロセス 0）、`--out-wav` 非上書き保護、終了コード 0/1/2。Python VOICEVOX（`T10.04.windows`）および macOS は別範囲 |
| ネイティブ録音（Win32 `waveIn` デバイス列挙・実録音・停止／確認・非上書き WAV 保存・取消） | 対応（`soda-desktop-recorder.exe`） | `cargo build --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-recorder`（`x86_64-pc-windows-msvc`）。Win32 `winmm`（`WaveInGuard` RAII）で 16 kHz / 16-bit モノラル PCM 録音（上限 60 秒 / 1.92 MiB）、`stop` 停止＋確認統計付き原子的保存、`cancel` 破棄（ファイル未作成）、開始前既存保護（exit `1`）、終了コード 0/1/2。macOS は別範囲 |
| Python 音声合成と Rust 側 `waveOut` 再生・停止（`T10.04.windows`） | 対応（`soda-desktop-voice.exe`） | `cargo build --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-voice`（`x86_64-pc-windows-msvc`）。利用者導入 Python＋`worker.py` 契約ワーカーとのループバック HTTP 通信、WAV 厳格検証、Win32 `waveOut`（`WaveOutGuard` RAII）実再生・stdin `stop` 即時停止・同デバイス再再生・`WorkerGuard` 子プロセス回収（残留 0）、`synthesize` 非上書き保護。VOICEVOX CORE 本体同梱および macOS（`T10.04.macos`）は別範囲 |
| Windows ネイティブ表示・設定（立ち絵・待機通知・会話・設定、`T10.01.windows`） | 対応（`soda-desktop-assistant-win.exe`） | `cargo build --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-assistant-win`（`x86_64-pc-windows-msvc`）。4 種の実 Win32 トップレベル窓（`操舵室の立ち絵` / `操舵室の待機通知` / `操舵室の会話` / `操舵室の設定`）、`WM_CLOSE` exit `0`、認証境界（exit 2/3）、schema 1 設定の原子的保存と未知 schema 2 fail-closed 拒否（元ファイル不変）。`T10.01.macos` およびタスクトレイ常駐アイコン本体は別範囲 |
| Windows スタンドアロン TUI（通常描画・日本語 UTF-8 入力・自動再接続・離脱・メディア／クリップボード／ファイル／質問／通知） | 対応（`soda-tui.exe`） | `cargo build --release --locked -p sodashitsu-tui --bin soda-tui`（`x86_64-pc-windows-msvc`）。`Ctrl+B q` 正常離脱（サーバー PTY 継続）、`Ctrl+B Ctrl+B` リテラル `0x02`、切断時 `"Reconnecting"` 表示と同一 `run_id` 自動再接続（12 秒上限・有界バックオフ）、Win32 コンソール RAII 復元。`--inline-images` アタッチ、PNG 画像アップロード（`upload-image`）、ファイルアップロード（`upload-file`）、Win32 実クリップボード貼付（`clipboard-paste`）、質問一覧・回答／取消（`questions`/`answer`）、拡張通知一覧（`notices`）に対応。管理操作は上段の CLI・TUI 管理操作を参照。`T9.03.macos` およびネイティブ端末ピクセル描画（Kitty/Sixel）は別範囲 |
| サーバー本体（`soda serve`）・GTK 代替 UI・VOICEVOX 音声再生・macOS | 本アーカイブ非対象（別範囲） | サーバー本体・GTK・音声合成は Linux / WSL2 配布（`docs/linux-release.md`）を利用 |

## 新規導入手順

1. 配布アーカイブ `sodashitsu-windows-x86_64-<commit12>.zip` を一時ディレクトリへ展開します。
2. 展開した `manifest.json` に記載された `files` 全エントリのバイト数および SHA-256 を検証し、各 `bin/*.exe` が有効な Windows PE（先頭 `MZ`）であることを確認します。
3. 検証通過後、導入ディレクトリ（例: `%LOCALAPPDATA%\sodashitsu\current`）へ配置します。
4. 動作確認:
   - `current\bin\sodactl.exe --help`（終了コード 0）
   - `current\bin\soda-desktop-webview.exe --help`（終了コード 0）
   - `current\bin\soda-desktop-screenshot.exe --help`（終了コード 0）

## 通常更新手順（v1 → v2）

1. 新版アーカイブを **稼働中の `current` とは別のステージディレクトリ**（例: `stage-v2`）へ展開します。
2. `stage-v2\manifest.json` の全ファイル SHA-256・バイト数および PE ヘッダーを検証します。
3. 稼働中の `soda-desktop-webview.exe` / `soda-desktop-screenshot.exe` を「閉じる」／`WM_CLOSE` で通常終了します（サーバー側の `soda serve` と実 PTY・ワークスペース状態は維持されます）。
4. 既存の `current` を `backup-prev` へ退避し、`stage-v2` を `current` へ切り替えます。
5. `current\bin\sodactl.exe state --url <URL>` 等で既存セッションおよびワークスペース UUID が維持されていること、および `soda-desktop-webview.exe` / `soda-desktop-screenshot.exe` が正常起動することを確認してから、不要になった `backup-prev` を削除します。

## 障害時の拒否と復旧・ロールバック

- **アーカイブ破損・検証失敗時**: `stage-*` 段階の `manifest.json` SHA-256 検証で不一致を検出した場合は切替を行わず、`stage-*` を破棄します。既存の `current` 配下のバイナリーおよびサーバー側の保存状態（`state-dir`）は一切書き換えられません。
- **切替後のロールバック**: 切替後に問題が生じた場合は、起動中の Windows バイナリーを終了し、`current` を退避して `backup-prev` を `current` へ戻します。サーバー側状態ファイルはそのまま継続利用できます。

## アンインストール

稼働中の Windows バイナリーを終了し、`current` および `backup-*` ディレクトリを削除します。

## 実機検証

```sh
python3 scripts/smoke_windows_release.py
```
