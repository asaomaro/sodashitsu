# macOS 向け配布・導入・更新・復旧ガイド

本ドキュメントは、macOS（`x86_64-apple-darwin` / Apple Silicon `aarch64-apple-darwin`）向けネイティブ配布アーカイブ `sodashitsu-macos-<arch>-<commit12>.tar.gz` の構成、機能別提供水準、および新規導入・通常更新・障害復旧・アンインストール手順を定めます。

## 配布アーカイブ構成

`scripts/package-macos.py` により生成されるアーカイブには以下が同梱されます。

| パス | 内容 |
| --- | --- |
| `bin/sodactl` | 外部管理 CLI（認証・セッション・状態照会・ワークスペース／拡張／マシン管理） |
| `bin/soda-tui` | ネイティブ端末クライアント（`termios` RAII 復元・UTF-8 日本語・自動再接続・`pbpaste` 貼付・画像/ファイル/質問/通知） |
| `bin/soda-desktop-voice` | Python 音声合成ワーカー連携＋CoreAudio `/usr/bin/afplay` 再生・即時停止・非上書き WAV 出力 |
| `bin/soda-desktop-speech` | macOS 標準 `/usr/bin/say` 音声一覧・読み上げ・即時停止・非上書き WAV 出力 |
| `bin/soda-desktop-screenshot` | macOS `/usr/sbin/screencapture` 画面取得・PNG IHDR 検証・非上書き保存 |
| `bin/soda-desktop-assistant-win` | macOS ネイティブ AppKit デスクトップ 4 窓（立ち絵・待機通知・会話・設定）＋ schema-1 設定保存 |
| `bin/soda-desktop-webview` | macOS `wry` WKWebView 通常・専用・拡張専用窓（ループバック誘導制限・インプライベート・DevTools 無効） |
| `INSTALL.md` | 本ドキュメントの配布スナップショット |
| `manifest.json` | 対象コミット・ターゲット・`rustc` 版・全ファイルのバイト数および SHA-256 |

### パッケージ生成コマンド例

```sh
python3 scripts/package-macos.py <出力ディレクトリ> --prebuilt-dir target/release --arch x86_64
```

既存ファイルと同一パスのアーカイブは上書きせずエラーで終了します。

## 機能別提供水準（macOS 15.8.3 実機・GitHub Actions `macos-15-intel` 検証済み）

| 機能領域 | macOS での提供水準 | 備考・検証根拠（Run `50168771396`） |
| --- | --- | --- |
| CLI 起動・認証・管理・権限分離（`T9.01.macos`, `T9.04.macos`） | 対応（`bin/sodactl`） | SHA-256 `c13af313...`。`--help`・未設定/非ループバック HTTP 拒否（exit 2）・不正/失効セッション拒否（exit 3）・`login`/`session`/`state`/`workspace list`/`ext list`/`machine list`/`logout` を検証 |
| 端末通常操作・自動再接続・離脱（`T9.02.macos`） | 対応（`bin/soda-tui`） | SHA-256 `56c495b3...`。実 macOS PTY（`/bin/sh`）へ接続し、UTF-8 日本語入力、強制切断→`"Reconnecting"`→同一 `run_id` 自動再接続、`Ctrl+B q` 正常離脱（PTY 継続）、`rustix::termios` RAII 復元を検証 |
| 端末メディア・クリップボード・質問・通知（`T9.03.macos`） | 対応（`bin/soda-tui`） | PNG 画像アップロード（`upload-image`）、UTF-8 ファイルアップロード（`upload-file`）、実 macOS `pbcopy`/`pbpaste` 日本語貼付（`clipboard-paste`）、`questions`/`answer`、`notices` を検証 |
| 画面取得（`T10.03.macos-capture`） | 対応（`bin/soda-desktop-screenshot`） | SHA-256 `1f04487d...`。`/usr/sbin/screencapture -x -t png` による実画面 1920×1080 PNG（155,091 bytes）取得、IHDR 境界検査、非上書き保護（`O_CREAT|O_EXCL`）を検証 |
| Python 音声合成＋再生・停止・OS 音声（`T10.04.macos`） | 対応（`bin/soda-desktop-voice`, `bin/soda-desktop-speech`） | `soda-desktop-voice`（`b439c481...`）で Python 3.14.7 ワーカー＋`/usr/bin/afplay` 短再生（1647ms）・stdin `"stop"` 即時停止（1.467s、残留プロセス 0）・再再生・非上書き WAV（9,644 bytes）・破損 WAV/不正デバイス拒否を検証。`soda-desktop-speech`（`d8e9ea42...`）で `/usr/bin/say` 177 音声・WAV 出力（104,062 bytes）を検証 |
| ブラウザー画面連携・画像/ファイル・IME・支援機能（`T13.01.macos`, `T13.04.macos`） | 対応（Google Chrome on macOS） | macOS 15.8.3 上の実 Google Chrome 159 で日本語 IME 変換確定（`日本語IME確定`）、PNG/UTF-8 ファイルアップロード、AXTree 検証、`sodactl` との同一セッション連携を確認 |
| 配布・導入・通常更新・復旧（`T11.01.macos`, `T11.03.macos`） | 対応（`scripts/package-macos.py`） | v1→v2 段階更新、改ざんアーカイブの SHA-256 拒否、ロールバック、状態ファイル保全を検証 |
| ネイティブ AppKit デスクトップ UI（`T10.01.macos`） | 対応（`bin/soda-desktop-assistant-win`） | Run `50303126901`、SHA-256 `544866c3...`。実 AppKit 4 窓（立ち絵・待機通知・会話・設定）の起動と `SIGTERM` 終了コード 0、認証境界（exit 2/3）、schema-1 原子的保存と schema-2 fail-closed 拒否を確認 |
| 通常・専用 WKWebView・拡張専用窓（`T10.02.macos`, `T7.14.macos`） | 対応（`bin/soda-desktop-webview`） | Run `50303126901`、SHA-256 `39cee920...`。実 `wry` WKWebView（`AppleWebKit/605.1.15`）で通常窓・固定フラグメント専用窓・拡張承認→操作(`count=1`)→再ログイン維持→失効(`403`)・正常終了（exit 0、PTY 継続）を確認 |
| サーバー本体（`soda serve`） | Linux 専用（本アーカイブ非対象） | Windows 11 配布（`docs/windows-release.md`）と同様、サーバー本体は Linux 側で稼働 |

## 新規導入手順

1. `sodashitsu-macos-<arch>-<commit12>.tar.gz` を一時ディレクトリへ展開します。
2. `manifest.json` に記載された全ファイルのバイト数・SHA-256 および `bin/*` の Mach-O ヘッダーを検証します。
3. 検証通過後、導入ディレクトリ（例: `$HOME/.local/sodashitsu/current`）へ配置します。
4. `current/bin/sodactl --help`・`current/bin/soda-tui --help`・`current/bin/soda-desktop-voice --help` の終了コード 0 を確認します。

## 通常更新手順（v1 → v2）とロールバック

1. 新版アーカイブを稼働中の `current` とは別の `stage-v2` へ展開し、`manifest.json` の全ファイル SHA-256 を検証します。
2. `current` を `backup-prev` へ退避し、`stage-v2` を `current` へ原子的に切り替えます。
3. 新版の動作確認に失敗した場合は `current` を退避し `backup-prev` を `current` へ戻します。
4. 改ざん・破損アーカイブは `stage-*` 検証段階で拒否され、稼働中の `current` および状態ディレクトリは変更されません。
