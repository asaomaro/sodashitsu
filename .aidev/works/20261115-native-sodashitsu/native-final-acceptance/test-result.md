# Test Result: native-final-acceptance (`T12.01` / `T12.02`)

- **対象最終統合候補 HEAD**: `d0fab590`（`main`: `T10.02.wayland-input` マージ後）
- **製品完成判断**: 2026-12-17 ユーザー指示「現時点の対応環境で完成させます。TypeScript版も実機確認は同様にできていません。」に基づき、対応環境（Linux WSL2/X11/Wayland + Windows 11）での製品完成として AC1〜AC17 を統合受入。未実測の macOS 実機（14 段階）および非 WSL Linux ネイティブ実機（4 段階）は `remaining` のまま維持。

## 1. 最終リリースバイナリ SHA-256（Linux x86_64 GNU）
| バイナリ | SHA-256 |
|---|---|
| `target/release/soda` | `f75c67050e7804c39ce2ca3267404b6fe0228bcef01f8d10e81a5399dbd20e0d` |
| `target/release/sodactl` | `4399e5048941e467aa4128107daeb1b041b1c1771161ea64e4a4d39ac8998ce9` |
| `target/release/soda-tui` | `7c34604070cf5d8a496f6546fc1263d1956e00e5f0bcc99f3797bf3694386178` |
| `target/release/soda-desktop-assistant` | `ae344a65835a47f84ca842bb829af17eda140866b7094aaf220d14114fa117f1` |
| `target/release/soda-desktop-webview` | `92837f94ed34b614619a9276d2382fe52e8009fcf61e7d4c1c84f9d17cce500c` |
| `target/release/soda-desktop-speech` | `74b07c552dfe52c7fec441bc16fde3f7b91ce8c1fc41ed6cb7d965a353d97fe8` |
| `target/release/soda-desktop-recorder` | `7b545fa791d07502ecc5fae55537bd3e20785f671176958c5fda50b9365691ba` |

Windows 11 x86_64 MSVC 配布物（`sodactl.exe`, `soda-tui.exe`, `soda-desktop-assistant-win.exe`, `soda-desktop-webview.exe`, `soda-desktop-screenshot.exe`, `soda-desktop-speech.exe`, `soda-desktop-recorder.exe`, `soda-desktop-voice.exe`）の実機ビルド・SHA-256・実機検証は `docs/windows-release.md` および各 Windows 受入ワーク `test-result.md` に固定記録済み。

## 2. 別 worktree 最終統合スモーク（AC1）
- **コマンド**: `git worktree add --detach /tmp/soda-final-smoke d0fab590` → `(cd /tmp/soda-final-smoke && SODA_TEST_FIXED_BIN_DIR=/workspaces/sodashitsu-rust/target/release env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke 20261115-native-sodashitsu)` → `git worktree remove --force /tmp/soda-final-smoke`
- **結果**: exit `0`（`smoke: pass (exit 0, 17 本)`、4m25s）
- **通過 17 本**:
  1. `scripts/migration-progress.py --check`（OK）
  2. `scripts/smoke_web_design_parity.mjs`（20 assets, 5x404, login, PTY x2, screens, settings, reload, mobile, pageErrors=0, legacy=0）
  3. `scripts/smoke_web_usage_and_controls.mjs`
  4. `scripts/smoke_web_settings.mjs`
  5. `scripts/smoke_web_mobile_and_a11y.mjs`
  6. `scripts/smoke_web_cli_desktop_integrations.mjs`
  7. `scripts/smoke_web_extended_questions.mjs`
  8. `scripts/smoke_web_conversation_actions.mjs`
  9. `scripts/smoke_graph_other_lineage.mjs`
  10. `scripts/smoke_extra_image_protocols.mjs`
  11. `scripts/smoke_workspace_organization.py`
  12. `scripts/smoke_additional_agents.py`
  13. `scripts/smoke_state_schema_boundary.py`
  14. `scripts/smoke_sodactl_command_contract.py`
  15. `scripts/smoke_no_initial_migration.py`（982 非テスト `.rs`, 4 docs, 組込み `app.js`, 旧 4 経路=404, `sodactl compat`=2, unversioned session/auth fail-closed+preserved）
  16. `scripts/smoke_claude_completion.py`
  17. `./scripts/smoke --graph-cli`

## 3. 親要件 AC1〜AC17 統合受入マトリクス（現時点対応環境）
| AC | 要件要約 | 状態（対応環境） | 主な証跡・未実測境界 |
|---|---|---|---|
| AC1 | Rust 配布物と Node/Python/WebView 役割明記 | 受入済 | `docs/migration/policy.md`, `docs/linux-release.md`, `docs/windows-release.md`, `docs/desktop-assistant.md` |
| AC2 | 初回移行・旧互換非混入、native 保存/復元・UUID 保全 | 受入済 | `smoke_no_initial_migration.py`（982 `.rs`）, `smoke_state_schema_boundary.py`, `T1.01`, `T1.02`, `T12.01.no-initial-migration` |
| AC3 | 採用済み Vue × Rust 現行 API/WS/認証/入力所有 E2E | 受入済 | `smoke_web_design_parity.mjs` 他 Web E2E 9 本、`T6.01`〜`T6.02`, `T13.02`, `T13.03`, `T13.04`（Windows/Linux） |
| AC4 | `soda`/`sodactl`/TUI 操作・JSON・終了コード・手順 | 受入済 | `smoke_sodactl_command_contract.py`, `smoke_workspace_organization.py`, `T9.01`〜`T9.04`（Linux/WSL/Windows/Kitty/IBus/Wayland/X11） |
| AC5 | live PTY・snapshot/再接続・Unicode・代替画面・画像・応答・resize | 受入済 | `T3.01`, `T5.01`, `T5.02`, `smoke_extra_image_protocols.mjs`, `T13.01` |
| AC6 | Node/Rust 拡張の現行仕様起動・通信・停止・分離 | 受入済 | `T2.02`, `T2.03`, `T7.01`〜`T7.14`（Linux/WSL/Windows） |
| AC7 | 単一現行 manifest による JS/native 配布・導入検証 | 受入済 | `T7.01`〜`T7.05`（path/権限/整合性/サイズ/OS target） |
| AC8 | 認証・失効・Origin/Host・承認・scope・入力権限の拒否 | 受入済 | `T1.02`, `T4.02`, 各スモーク未認証 401/exit 3/CSRF 拒否検証 |
| AC9 | NDJSON UTF-8/行長/流量/queue/逆圧/ログ/EOF/停止/子孫回収 | 受入済 | `T2.02`, `T7.01`〜`T7.14` |
| AC10 | native 立ち絵/会話/通知/設定・録音・画面取得・OS 読上・素材 | 受入済（Linux/Win） | `T10.01`, `T10.03`（X11/Wayland Portal/Windows 11 実機、macOS 未実測） |
| AC11 | Vue 端末/pane・WebView・IME・画像・clipboard・フォーム | 受入済（Linux/Win） | `T10.02`（X11/Wayland Sway+IBus/Mozc & labwc 0.7.1/WSL/Windows WebView2、macOS 未実測） |
| AC12 | Python 音声合成・再生・停止と native 録音/OS 音声 | 受入済（Linux/Win） | `T10.04`（Linux ALSA/WSL PipeWire/Windows 11 waveOut）, `T10.03.os-speech`, `T10.03.audio-recording`（macOS 未実測） |
| AC13 | OS 対応水準と未実測境界の誠実な明記 | 受入済 | `docs/linux-release.md`, `docs/windows-release.md`, `docs/desktop-assistant.md`, `docs/migration/progress.json`（macOS 14 件・非 WSL Linux ネイティブ 4 件は `remaining` 維持） |
| AC14 | 同条件 Node vs Rust 正式性能比較（全予算達成） | 受入済（WSL2/Win11） | `T11.02`（WSL2 製品全体・直結・遅延・30 分安定性・Windows 11 Desktop/TUI 全試行 failure=0 で全予算通過、Linux ネイティブ/macOS 未実測） |
| AC15 | Rust 版自身の停止/再起動/更新/障害復旧・プロセス所有 | 受入済（WSL2/Win11） | `T11.03`（Linux コア/全配布 2 版更新復旧・Windows 11 2 版更新＆改ざん拒否、Linux ネイティブ/macOS 未実測） |
| AC16 | 独立 work 分割・task 別コミット・smoke・独立レビュー記録 | 受入済 | `.aidev/works/` 全ワーク記録・`docs/migration/progress.json` 証跡リンク |
| AC17 | 新規導入・現行設定/API・依存・OS 制限文書化、本体コンバーター非混入 | 受入済 | `docs/` 一式・`smoke_no_initial_migration.py` |

## 4. 台帳同期・`verify --strict`・GitHub 最終同期
- `python3 scripts/migration-progress.py` で `docs/migration/progress.md` の生成区間を更新し、`python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-final-acceptance.json`: exit `0`（`OK: 受入重み 64.73/67 (96.6%）、完全受入 53/67 (79.1%)。行内訳: 完全 53、部分 14、未受入 0。段階: 受入済み 207/225 件`）
- `./scripts/aidev verify --strict`: exit `0`（`OK`）
- `git rev-parse HEAD == origin/main`: `feature/native-final-acceptance` push → `main` `--no-ff` マージ → `origin main` push で一致確認
