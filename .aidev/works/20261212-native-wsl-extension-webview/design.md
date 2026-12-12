# 仕様策定: WSLg 専用窓での拡張メインアプリ承認・操作・失効の正式受入（T7.14.linux-wsl）

## 1. 方針と既存実装の再利用
- 製品コード（`crates/desktop-assistant`, `crates/server`, `web/adopted`）の変更は前提としない（実機検証で WSL 固有不具合が発覚した場合のみ最小修正する）。
- 固定 release バイナリー `target/release/soda`・`target/release/soda-desktop-webview`・`target/release/examples/app`（`crates/extension-sdk/examples/app.rs`） および Node.js SDK サンプル `packages/extension-sdk/examples/app.mjs` を使用する。
- 既存の Linux X11 検証スクリプト `scripts/smoke_desktop_extension_webview.py`（`Operator`, `prepare_project`, `ExtensionTrace`, `HeldAction`, `positive`, `increment`, `active_registration`）と `scripts/smoke_desktop_webview.py`（`WINDOW`, `physical_type`, `close`, `window`, `trace_browser`, `processes_of`, `no_living_process`）を再利用し、WSL2 固有条件（実 `WSL_INTEROP` / `WSL_DISTRO_NAME` 保持、adopted Vue のトークン入力欄ロール探索と初回モーダル `"スキップ"` 処理、実機 WSLg `DISPLAY=:0` 起動・閉鎖確認）を組み合わせた `scripts/smoke_wsl_extension_webview.py` を追加する。

## 2. 検証設計

### 2.1 隔離環境・前提条件
- `umask 077`、作業ルート・`HOME`・`XDG_*`・`state`・`project` はすべて `0700`、`.soda/extensions.json` は `0600`。
- 環境変数から `SODA_*` を除去する一方、WSL2 実機証明として `WSL_INTEROP` と `WSL_DISTRO_NAME` が実行環境に存在することを確認・保持し、`GDK_BACKEND=x11` と AT-SPI 観測に必須の `NO_AT_BRIDGE=0` を固定する。また `gui.WINDOW = WINDOW` を設定する。
- 再利用する `smoke_desktop_webview.window(binary, url, args=())` は `env` 引数を持たず親プロセスの `os.environ` を継承するため、スクリプト側で `SODA_*` 除去・隔離 `HOME` / `XDG_CONFIG_HOME` / `XDG_STATE_HOME` / `XDG_DATA_HOME`・`GDK_BACKEND=x11`・`NO_AT_BRIDGE=0` を `os.environ`（または同等の隔離 `env` を渡す起動ラッパー）へ適用してから WebView を起動する。
- 待機はすべて条件待機（`until` / `screen.observe`）とし、固定 sleep による判定は行わない。

### 2.2 モード 1: WSL2 物理 X11 対話 E2E（`--mode xvfb` / AC1）
`PATH="$PWD/.git/aidev-notification-fixtures/gui/usr/bin:$PATH" xvfb-run -a -s "-screen 0 1280x900x24" dbus-run-session -- python3 scripts/smoke_wsl_extension_webview.py --mode xvfb` で実行する。

1. **未認証拒否（HTTP 401）**:
   - 隔離 `soda` 起動直後に、未認証で `GET /api/v1/extensions` と `POST /api/v1/extensions/reload` を送信し、双方とも HTTP `401` を返すことを検証する。
2. **Rust 拡張（`target/release/examples/app`（`crates/extension-sdk/examples/app.rs`））および Node.js 拡張（`node packages/extension-sdk/examples/app.mjs`）それぞれでの一連フロー**:
   - 隔離 git プロジェクトへ `.soda/extensions.json`（`schema_version: 1`, `display: "sdk-app"`, `title: "SDK desktop"`, `requires_project: true`）を配置し、`apps/change`（`set_project`）＋`POST /api/v1/extensions/reload` で登録する。
   - **承認前未起動**: `GET /api/v1/extensions` で `decision == "pending"` かつ `run_id is None` であることを確認する。
   - **承認・アプリ作成**: `extensions/change`（`kind: "approve"`）で承認し、`run_id` 発行と `apps/catalog` の `main.available == True` を確認後、`apps/change`（`kind: "create"`）で拡張メインアプリを作成する。
   - **初回 `soda-desktop-webview` 起動・実 X11 ログイン・操作**:
     - `ExtensionTrace` プロキシ経由で `soda-desktop-webview --url <proxy_url>` を起動する。
     - 未ログイン状態で `"操舵室 WebView"`・`"ログイン"` が見え、拡張ボタン `"増やす"` が見えないことを確認する。adopted Vue のログイン画面（`web/adopted/packages/web/src/components/LoginView.vue`）ではトークン入力欄に `"ログイントークン"` が付かないため、ロール（`"password text"` / `"entry"` / `"text"`）探索でトークン入力欄ノード `token_field` を取得し、`physical_type(token + "\n", token_field, click=True)` でログインする。
     - adopted Vue の初回ウェルカムモーダル（`"スキップ"`）が表示された場合は AT-SPI `do_action(0)` で閉じる。
     - 拡張アプリタブ（`"SDK desktop"` またはアプリタブ要素）を AT-SPI で開いて `"SDK app count 0"` と `"増やす"` を観測する。
     - `physical_type("\n", face["増やす"])` で `"増やす"` を実行し、`"SDK app count 1"` へ更新されることを確認する。
   - **通常閉鎖・別セッション実 PTY 継続・再ログイン状態維持**:
     - `"閉じる"` 押下前に `WebKitWebProcess` / `WebKitNetworkProcess` の存在を観測し、`close()` で exit `0`・WebKit 子プロセス全回収を確認する。
     - 閉鎖後も別セッションの実 PTY（事前作成済みペイン）へコマンドを送って出力を確認し、サーバーおよび実 PTY が継続動作していることを証明する。
     - 再度 `soda-desktop-webview --url <proxy_url>` を起動して実 X11 ログインし、拡張アプリタブを開いて同一 `run_id` の状態 `"SDK app count 1"` が維持されていることを確認する。
   - **無効化による旧実行失効（HTTP 404/409 + UI/状態反映）**:
     - `HeldAction` ゲートを設定した状態で `"増やす"` を操作して旧 `run_id` 向け `POST /api/v1/displays/action` を捕捉・保留する。
     - その間に `extensions/change`（`kind: "enabled", enabled: False`）で拡張を無効化し、UI から `"増やす"` が消えて無効化状態が反映され、かつ API 上 `run_id is None` になることを確認する。
     - 保留していた旧 `run_id` アクションを解放し、サーバーが HTTP `404` または `409` で拒否することを確認する。
   - **最終閉鎖・継続確認**:
     - `"閉じる"` で exit `0`・WebKit 子プロセス全回収を確認し、閉鎖後も `soda` サーバーと別セッション実 PTY が継続動作することを確認する。

### 2.3 モード 2: 実機 WSLg `DISPLAY=:0` 起動・通常閉鎖確認（`--mode wslg` / AC2）
`GDK_BACKEND=x11 dbus-run-session -- python3 scripts/smoke_wsl_extension_webview.py --mode wslg` で実行する。
- 実機 WSLg `DISPLAY=:0` の存在を確認し、承認済み Rust 拡張（`run_id` 稼働中）＋実 PTY を持つ隔離 `soda` に対し `soda-desktop-webview --url <SODA_URL>` を起動する。
- AT-SPI で `"操舵室 WebView"`・`"ログイン"`・`"閉じる"` および `WebKitWebProcess`/`WebKitNetworkProcess` を観測し、`"閉じる"` 押下で exit `0`・WebKit 子プロセス全回収を確認する。
- 閉鎖後も承認済み拡張（同一 `run_id` 稼働中）および別セッション実 PTY が継続動作することを確認する。

## 3. ドキュメント・スモーク・台帳更新（AC3・AC4・AC5）
- `docs/desktop-assistant.md`: WSL2 + WSLg 環境節に、`soda-desktop-webview` での Rust・Node.js JS 拡張メインアプリ（承認・操作・再ログイン・失効）対応、既検証の Linux WebKitGTK 環境との区別、および WSLg ネイティブ Wayland（`GDK_BACKEND=wayland`）非対応境界を追記する。
- `./scripts/aidev smoke`（17/17 本）を実行して退行なしを確認する。
- `docs/migration/progress.json`: `T7.14.linux-wsl` のみ `status: "accepted"`、`evidence` と `progressNote` を追記（`note`・重み・他段階は不変）。`docs/migration/progress.md` の自動生成ブロックと `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` で整合性を確認する。

## AC 対応
- AC1: WSL2 物理 X11 対話 E2E（`scripts/smoke_wsl_extension_webview.py --mode xvfb`）による未認証 401・Rust 拡張＆Node.js JS 拡張の承認前未起動→承認→操作（0→1）→閉鎖＆再ログイン状態維持（1）→無効化失効（404/409＋UI/API 反映）→閉鎖＆WebKit 回収・別セッション実 PTY 継続確認
- AC2: 実機 WSLg `DISPLAY=:0` での `scripts/smoke_wsl_extension_webview.py --mode wslg` による `"操舵室 WebView"` 起動・AT-SPI 観測・`"閉じる"` exit `0`・WebKit 子プロセス全回収・承認済み拡張および実 PTY 継続確認
- AC3: `docs/desktop-assistant.md` への WSL2 + WSLg（`GDK_BACKEND=x11`）拡張専用窓対応・既検証 Linux WebKitGTK 環境との区別・WSLg Wayland 非対応境界の追記
- AC4: `./scripts/aidev smoke`（17/17 本）全通過
- AC5: `docs/migration/progress.{json,md}`・親 `tasks.md` 同期と `python3 scripts/migration-progress.py --check --previous` 通過
