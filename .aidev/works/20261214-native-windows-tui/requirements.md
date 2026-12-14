# 要件定義: Windowsの端末で通常操作と再接続を行う（T9.02.windows）

## 目的
Windows 11（`x86_64-pc-windows-msvc`）向けのネイティブ端末クライアント `soda-tui.exe`（`crates/tui`）を実装・実機検証し、既存の管理 WS・バイナリー投影ストリームへ接続して端末描画、通常キー・日本語 UTF-8 入力、通信断からの同一 `run_id` 自動再接続、および `Ctrl+B q` による正常離脱（サーバー側 PTY 継続）ができることを確かめ、親台帳 `T9.02.windows` を受け入れる。

## 対象範囲
- **Windows ネイティブ TUI バイナリー（`crates/tui/src/bin/soda_tui.rs`・`crates/tui/Cargo.toml`）**:
  - `crates/tui/src/lib.rs` の `#![forbid(unsafe_code)]` と既存 Linux TUI 挙動を維持したまま、`[[bin]] name = "soda-tui"` を追加する。
  - CLI 契約: `soda-tui --url http://127.0.0.1:PORT --pane <UUID>`（`SODA_SESSION` 環境変数で認証）。`--help` は exit `0`、不正引数・非ループバック URL・不正 UUID・`SODA_SESSION` 未設定は exit `2`、認証拒否は exit `3`、対象ペイン不在・終了は exit `1`。
  - Win32 コンソール接続時は RAII ガードで VT 出力（`ENABLE_VIRTUAL_TERMINAL_PROCESSING`）および raw 入力（`ENABLE_VIRTUAL_TERMINAL_INPUT`・行バッファ/エコー無効化）を設定し、終了・Drop 時に元のコンソールモードへ確実に復元する（パイプ／ConPTY 経由の標準入出力にも対応）。
  - `sodashitsu-tui::connection::Endpoint`・`Projection`・`screen::paint` により管理 WS の投影フレーム（`IncomingFrame::Terminal`）を描画して `Writer::ack` で確認応答し、標準入力からの通常キー・日本語 UTF-8・制御シーケンスを `Writer::input`（`PendingInput` + `IncomingFrame::Reply`）で転送する。
  - `Ctrl+B` に続く `q` でサーバー側 PTY を維持したまま正常終了（exit `0`）し、`Ctrl+B` に続く `Ctrl+B` はリテラル `0x02` として転送する。
  - 通信断（トランスポート切断）時は再接続画面を描画し、`Endpoint::connect_in_tab(..., Some(initial_run_id))` により同一 `run_id` へ有界バックオフ（最大 12 秒）で自動再接続して描画・入力を再開する。認証失効やペイン終了時は再接続を打ち切って終了する。
- **検証・ドキュメント・台帳**:
  - Windows MSVC 単体テスト（CLI 解析・`Ctrl+B q` 離脱ステートマシン）・Linux 回帰チェック・Windows MSVC リリースビルド（`soda-tui.exe`）を実施する。
  - 実機 Windows 11 スモーク `scripts/smoke_windows_tui.py` により、CLI/認証境界、端末描画、通常キー・日本語 UTF-8 入力、TCP プロキシ強制切断からの同一 `run_id` 自動再接続と環境変数継続確認、および `Ctrl+B q` 離脱（exit 0・PTY 継続）を検証する。
  - `docs/windows-release.md` へ `soda-tui.exe` のビルド・利用・境界を追記する。
  - `docs/migration/progress.json` の `T9.02.windows` のみを `accepted` に同期し、`docs/migration/progress.md`・親台帳を更新する。

## 非対象範囲
- Windows TUI でのメディア・ファイル・クリップボード・質問・通知（`T9.03.windows`）、Windows CLI/TUI の残る管理操作（`T9.04.windows`）、Linux 追加端末・IME（`T9.02.extra-input`）、macOS（`T9.02.macos`）。
- 既存 Linux TUI（`crates/tui` の Linux 経路）や旧 Node 互換処理の変更。

## 受け入れ基準（AC）
- [ ] AC1: **CLI・認証境界とビルド（単体テスト＋実機）**: `soda-tui.exe --help` が exit `0`、不正引数・非ループバック URL・不正 UUID・`SODA_SESSION` 未設定が exit `2`、無効セッションが exit `3` を返すこと。`Ctrl+B q` / `Ctrl+B Ctrl+B` デコーダーおよび CLI 解析が Windows MSVC / Linux 両方の単体テストを通過し、`crates/tui/src/lib.rs` の `#![forbid(unsafe_code)]` を維持すること。
- [ ] AC2: **Windows 11 実機での描画・通常キー・日本語 UTF-8 入力**: 隔離 `soda serve` の実 bash PTY ペインに対し、Windows 11 実機で起動した `soda-tui.exe` が端末投影を描画し、通常キーおよび日本語 UTF-8 入力を実 PTY へ正しく届けられること。
- [ ] AC3: **通信断からの同一 `run_id` 自動再接続と正常離脱**: 接続途中の強制 TCP 切断後に `soda-tui.exe` が再接続状態を表示し、同一 `run_id` へ自動再接続して切断前に設定したシェル環境変数を同一 PTY から観測できること。さらに `Ctrl+B q` で終了コード `0` により離脱し、サーバー側 PTY が同一 `run_id` のまま継続していること。
- [ ] AC4: **ドキュメント・標準スモーク・台帳整合**: `docs/windows-release.md` へ `soda-tui.exe` を追記し、`cargo fmt -p sodashitsu-tui -- --check`、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、`./scripts/aidev verify --strict` が通過すること。
