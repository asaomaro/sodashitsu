# 判断記録: WSL2で製品全体とデスクトップ待機をNode版と正式比較する（T11.02.wsl-full）

## D1. `voice-python` の常駐／オンデマンド挙動
- 両版とも同一の VOICEVOX CORE 0.17.1 資産（`$HOME/.local/share/sodashitsu/voice-core/{python,runtime}`、`/usr/bin/python3`）を用い、測定開始前に話者一覧の取得を 1 回完了させる（音声デバイスなし）。
- 固定 Node 版（`176b2025`）は `VoiceHost.ts` により `<stateDir>/voice-core.json`（`transport: "http"`, `enabled: true`）で `worker.py --managed` を常駐子プロセスとして起動し、`/speakers` 完了後も常駐するため `voice-python` role として採取対象に含める。
- 現 HEAD Rust 版（`soda voice speakers`）はオンデマンド実行で話者一覧取得完了後に Python 子プロセスが終了するため、待機・負荷中は `voice-python` の常駐プロセスが 0 件となる（実態どおり記録し、架空のプロセス追加は行わない）。

## D2. WSLg 表示環境と Electron 45 起動条件
- ホストは WSLg XWayland `DISPLAY=:0`（`/tmp/.X11-unix/X0`）を備え、`Xvfb` は未導入である。両版とも `DISPLAY=:0`・`GDK_BACKEND=x11`（`WAYLAND_DISPLAY` 未設定）で統一する。
- Node 基準版の `packages/desktop-assistant`（Electron 45.1.0、SHA-256 `e8163fea6fc43e35fd1c36d330a7f11ec4cf25ca7eb70aa66579af14b2c854da`）はユーザー承認のうえ `electron/install.js` で取得し、`--no-sandbox` 付与で WSLg `DISPLAY=:0` 上に安定起動する（親＋子 3 プロセス）ことを確認した。
- Rust 版 `soda-desktop-assistant portrait` も同一の隔離環境（`HOME`/`XDG_*` 隔離、`DISPLAY=:0`, `GDK_BACKEND=x11`）で安定起動（1 プロセス）することを確認した。

## D3. AC6 コア短時間退行確認の結果（`686ee0a4`）
- 現 HEAD（`686ee0a472e07df46ba9cb02cbe721fb023bf24f`、`rustc 1.100.0`）の `target/release/soda`（SHA-256 `93f99eb3da678c60d0b35d9f46124075be9d6f978dd2a7ac31256e78f69a40a3`）に対し、`tools/perf/linux_tab_idle.py`（既定 5s warmup / 20 サンプル / 1・9・32 ペイン × 3 回）を実行し `evidence/core-idle-sanity.json.gz`（展開後 SHA-256 `40b3ed1d0ba9be956f0f8d252b75e4c039dd3182edca74d937cae4b2f2693221`）へ保存した。
  - 1 ペイン: PSS 40.59 MiB（受入時 Node 166.66 MiB 比 0.244× ≤ 0.70×）、CPU 0.033%（≤ 0.50%）
  - 9 ペイン: PSS 60.94 MiB（受入時 Node 149.46 MiB 比 0.408× ≤ 0.70×）、CPU 0.033%（≤ 0.50%）
  - 32 ペイン: PSS 118.44 MiB（受入時 Node 171.88 MiB 比 0.689× ≤ 0.70×）、CPU 0.017%（≤ 0.50%）
- 受入時 Rust（`eed0a514`: 26.12 / 46.42 / 102.53 MiB）からはペイン数によらず一定の +14.5〜15.9 MiB 増（10% 超）。全ペイン数で定数増分であるためペイン当たりのメモリリークではなく、採用版 Vue 埋め込み・拡張/遠隔機能追加に伴うバイナリ常駐部（`soda` 107 MiB）の増加に起因する。予算（≤0.70× Node）は全条件で満たすが、AC6.4 に従い後続の調査項目として記録する。

## D4. AC5 WebView 閉鎖を Rust 絶対値予算のみとする理由
- `fixtures/perf/conditions.json` の `webviewCloseSeconds = 5` は、独立 WebView ホスト（`soda-desktop-webview`＋WebKit2GTK 子プロセス）を閉じた際に 5.0 秒以内で完全回収され、サーバー側の PTY 実行（`run_id`）と再接続が維持されるという Rust 固有のプロセス分離契約である。Electron 版は主プロセス常駐であり同一の独立ホスト終了経路を持たないため、Node 版との比較は行わない。
