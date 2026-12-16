# 仕様設計: WSL2で製品全体とデスクトップ待機をNode版と正式比較する（T11.02.wsl-full）

## 1. 方針
- 既存基盤（`tools/perf/sample_linux.py`、`tools/perf/protocol.py`、`tools/perf/node_reference_artifact.py`、`tools/perf/linux_tab_idle.py`、`tools/perf/linux_node_idle.py`、`tools/perf/linux_paired_idle.py`、`fixtures/perf/conditions.json`）を再利用し、製品全体の新しい汎用計測基盤は作らない。
- 製品コードは変更しない。追加するコードは `tools/perf/` の最小限の起動・PID/role 検出・WebView 閉鎖計測スクリプトと単体試験だけに絞る。
- 実稼働中のサーバー・PTY・実状態・資格情報、および `/workspaces/sodashitsu`・`/workspaces/sodashitsu-main-live-assistant-agents` の作業ツリーは一切変更しない。固定 Node 版は `/tmp` への `git archive 176b2025` 展開からビルドし、全試行で隔離 state-dir・XDG_CONFIG_HOME・port・合成リポジトリだけを使う。
- 正式な長時間測定（計約3時間）は、短い予備確認（`--quick`）で起動・role 分類・drain・Electron/WSLg 動作を確かめた後に、コミット済みの候補で 1 回だけ実施する。

## 2. 依拠する既存の事実（一次資料）
- 性能プロトコル・予算の正典: `fixtures/perf/conditions.json:1-56`、`.aidev/works/20261114-rust-migration/design.md:264-296`、`docs/migration/performance.md:1-45`。
  - `productTotalRatio = 1.05`（PSS / CPU とも）、`desktopPssRatio = 0.60`、`idleCpuRatio = 0.80`、`idleCpuFloorPercent = 0.5`、`webviewCloseSeconds = 5`。
  - `protocol.py:79-96` の `targetGroup` は `server-tui` / `native-desktop`（`paneCount=0`, `webviewOpen=false`）/ `product-total`（`paneCount in [1,9,32]`）を既に定義し、`product-total` の role 集合は `{server, tui, pty-helper, terminal-worker, desktop, desktop-core, desktop-ui, media-helper, extension-node, extension-native, voice-python, webview, web-browser}`。
- 既存 Linux 採取・隔離パターン: `tools/perf/sample_linux.py`（`smaps_rollup` PSS/RSS＋`stat` CPU、PID 再利用を starttime で拒否）、`tools/perf/linux_paired_idle.py`（`SIDES=("reference","candidate")` 交互実行、CPU 固定、前後電源プラン照合、`unshare` 隔離、直接接続）。
- 固定 Node 基準版の再現手順: `.aidev/works/20261122-native-node-reference-calibration/build.md`、`tools/perf/node_reference_artifact.py:9-68`（`REFERENCE = "176b20258b2082fa92b70abebc07e08e3023caef"`、`BUILT_TREES` に `packages/desktop-assistant/dist` と `packages/server/assets/assistant-host` を含む）。
- 現ホストの環境確認結果（2026-12-16）:
  - Rust release バイナリ: `target/release/soda`、`target/release/soda-desktop-assistant`、`target/release/soda-desktop-webview` が存在する。
  - Node.js `v26.13.1`（基準版と同一）、`pnpm 12.10.1`、`/usr/bin/python3`、VOICEVOX CORE 0.17.1 資産（`$HOME/.local/share/sodashitsu/voice-core/`）が存在する。
  - 表示環境: WSLg XWayland `DISPLAY=:0`（`/tmp/.X11-unix/X0`）が存在する。`Xvfb` は未導入（`docs/linux-release.md:75-76` に従い `GDK_BACKEND=x11`＋`DISPLAY=:0` を使用）。
  - ブラウザー: `web/node_modules/@playwright/test` 配下の Playwright 同梱 headless Chromium（実パスとバージョンは T1 で確定・記録する）。
- **未確認事項（T1 で実測・確定し、成立しない場合は比較不成立として記録）**:
  1. 固定 Node `176b2025` の `packages/web`（ブラウザ配信資産）および `packages/desktop-assistant`（Electron 45.1.0）が `/tmp` 展開先でビルドでき、WSLg `DISPLAY=:0`（`--no-sandbox` 等の要否を含む）で立ち絵待機状態（WebView なし）として安定起動するか。
  2. Node 側・Rust 側それぞれの `voice-python` 常駐／終了挙動（話者一覧取得後にワーカープロセスが残るか、オンデマンド終了するか — D1）。

## 3. 測定構成（両版で同一の有効機能）
| 機能 / role | 固定 Node 版（`176b2025`） | 現 HEAD Rust 版（`soda` 等） | 同一条件の担保 |
|---|---|---|---|
| `server` | `node packages/server/dist/main.js serve` | `target/release/soda serve` | 隔離 `--state-dir`・loopback port・132×43・scrollback 5000 |
| `tui` | `packages/tui/dist/index.js`（操作用 TUI＋寸法保持 WS 1 本） | `target/release/soda` TUI（操作用 TUI＋寸法保持 WS 1 本） | 既受入 `linux_paired_idle.py` と同一の 2 接続直結 |
| `extension-node` | 承認不要な合成ユーザー拡張 1 件（同一 `node v26.13.1`） | 同一の合成ユーザー拡張 1 件（同一 `node v26.13.1`） | 同一の拡張スクリプト・設定で常駐起動を確認 |
| `voice-python` (D1) | 同一 `$HOME/.local/share/sodashitsu/voice-core` で話者一覧を 1 回取得 | 同一 `$HOME/.local/share/sodashitsu/voice-core` で話者一覧を 1 回取得 | 音声デバイスなし。取得後に残存する Python プロセスがあれば `voice-python` として全 PID を採取し、オンデマンド終了する場合は両版の挙動を `effectiveSettings` と `decisions.md` に明記 |
| `web-browser` | 固定 headless Chromium 1 インスタンスで Vue にログインし対象ペインを表示 | 同一 headless Chromium 1 インスタンスで埋込 Vue にログインし対象ペインを表示 | 同一 Chromium バイナリ・viewport・ログイン経路。負荷時は最終マーカー到達を確認 |
| `desktop` | Electron 45.1.0 `packages/desktop-assistant`（立ち絵のみ、WebView 閉） | `target/release/soda-desktop-assistant portrait --live`（立ち絵のみ、WebView 閉） | WSLg `DISPLAY=:0`（`GDK_BACKEND=x11`）。Electron のレンダラー／GPU／ユーティリティ子プロセスもすべて `desktop` role に含める |

## 4. 採取・検証手順
### 4.1 コア退行確認（AC6）
- 現 HEAD の `soda` / `soda-desktop-assistant` / `soda-desktop-webview` の source commit・SHA-256・`rustc -V` を固定記録する。
- `tools/perf/linux_tab_idle.py` の既定短時間モード（`--quick` なし：5 秒 warmup・20 サンプル・1/9/32 ペイン × 3 回）を実行し、結果を `evidence/core-idle-sanity.json.gz` へ保存する。受入済み Node 基準値（166.66 / 149.46 / 171.88 MiB）比 ≤0.70、CPU ≤max(0.8×Node, 0.5%) および受入済み Rust 値（26.12 / 46.42 / 102.53 MiB）からの差分を確認する。

### 4.2 製品全体の待機・負荷（AC1〜AC3）
- 新設する `tools/perf/linux_paired_product_total.py` は `linux_paired_idle.py` の交互順序（`SIDES=("reference","candidate")`、`observations`）・CPU 固定・電源プラン前後照合・`sample_linux.py` 採取・`protocol.py validate` 検証を再利用する。
- 各試行の開始時と終了時に、サーバー・TUI・ブラウザー・デスクトップの各ルート PID から子孫プロセス木を走査し、PID＋`starttime` と role 対応を確定する。開始・終了間で PID/starttime 集合が変化した試行、未分類子プロセスがある試行、必須 role（`server`, `tui`, `extension-node`, `web-browser`, `desktop`）が欠けた試行は `failure` として失敗のまま記録する（削除や撮り直しによる隠蔽を禁止）。
- **アイドル（AC2）**: 1・9・32 ペイン × 各版 3 回 ＝ 計 18 試行（各 60s warmup ＋ 180×1s サンプル）。
- **負荷（AC3）**: 1・9・32 ペイン × 各版 3 回 ＝ 計 18 試行。第 1 ペインへ `fixtures/perf/ansi-load.bin`（1 MiB）を 64 KiB/s で流し、TUI の drain 完了とブラウザー側の最終マーカー到達を照合する。

### 4.3 ネイティブデスクトップ待機（AC4）
- `targetGroup = "native-desktop"`, `paneCount = 0`, `webviewOpen = false`。
- Node（Electron 45 `desktop-assistant` 親＋全子プロセス）と Rust（`soda-desktop-assistant portrait` 親＋全子プロセス）を交互に各 3 回 ＝ 計 6 試行（各 60s warmup ＋ 180×1s サンプル）採取し、PSS ≤0.60×Node、CPU ≤max(0.8×Node, 0.5%) を判定する。

### 4.4 WebView 閉鎖終了時間（AC5）
- `tools/perf/linux_webview_close.py` により、隔離 `soda serve` 上の実 PTY（固定 `run_id`）に対し `soda-desktop-webview --url ...` を `GDK_BACKEND=x11` で起動し、Vue ログイン→実 PTY 出力表示→閉鎖操作（ウィンドウ閉鎖 / `WM_DELETE_WINDOW` 相当）→host および全 WebKit 子プロセス消滅までの経過時間を 30 回計測する。
- 各回で ① 終了時間 ≤5.0 秒、② サーバー側で同一 `run_id` の PTY が稼働継続、③ 再起動・再ログインで同一 PTY の出力が再表示されること、を検証する。
- `tools/perf/protocol.py validate` 互換のマニフェスト契約は `scenario="latency"`, `targetGroup="product-total"`, `paneCount=1`, `operation="webview-close"`, `processRoles=["server", "webview"]`（30 試行、`milliseconds` に各回の閉鎖所要時間）とする。
- Node 版で比較しない理由（Electron の BrowserWindow 閉鎖は主プロセス常駐であり、独立 host プロセス回収の絶対値予算 5.0 秒は Rust 専用契約）を `decisions.md` と `test-result.md` に明記する。

## 5. 比較不成立・予算超過の扱い（AC7, AC8）
- 機能差・OS 差・起動不能（例: Electron 45 が WSLg で起動不可、または同一拡張・音声が片方で成立しない）が生じた場合は、数値を捏造せず「比較不成立」として記録し、`T11.02.wsl-full` は受入にしない。
- いずれかの予算を超過した場合も失敗・全生データを保存し、`T11.02.wsl-full` は受入にせず原因と実測値を利用者へ報告する。
- 全 AC を満たした場合のみ、`T11.02.wsl-full` を `accepted` に同期し、あわせて `T11.02.load` の evidence へ `.aidev/works/20261123-native-single-pane-load-cpu/test-result.md` を追記する。
