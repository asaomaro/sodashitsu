# Design: 20261217-20261217-native-linux-ci-acceptance

## 1. アーキテクチャと検証構成
- **ワークフロー**: `.github/workflows/linux-native-acceptance.yml`（`workflow_dispatch` + `push` 対象ブランチ `feature/native-linux-ci-acceptance`）
  - **Job 1 (`linux-native-release`)** (`runs-on: ubuntu-latest`):
    - 非 WSL 確認（`uname -a`、`/proc/version` に `microsoft`/`WSL` 非含有、`WSL_DISTRO_NAME`/`WSL_INTEROP` 未設定）。
    - システム依存導入（GTK3, WebKitGTK 4.1, `xvfb`, `dbus-x11`, `at-spi2-core`, `python3-gi`, `gir1.2-atspi-2.0`, `xclip`, `espeak-ng` 等）および Rust release ビルド（`soda`, `sodactl`, `soda-desktop-assistant`, `soda-desktop-webview`, `soda-desktop-speech`, `soda-desktop-recorder`）。
    - `scripts/package-linux.py`（コア v1/v2）→ `scripts/smoke_linux_release.py` 実行（AC1）。
    - `scripts/package-linux.py --full`（全配布 v1/v2）→ `scripts/smoke_linux_native_release.py` 実行（AC2: `Xvfb` + `dbus-run-session` 上の GTK3 設定窓・WebKitGTK WebView・Node.js JS 拡張・`soda-desktop-speech`・v1→v2 通常更新・ポート競合起動失敗復旧）。
  - **Job 2 (`linux-native-perf`)** (`runs-on: ubuntu-latest`, `timeout-minutes: 90`):
    - `asaomaro/sodashitsu-ts` @ `176b20258b2082fa92b70abebc07e08e3023caef` を `../sodashitsu-ts` へ checkout → `git archive` + `pnpm install --frozen-lockfile && pnpm build` + `tools/perf/node_reference_artifact.py` で固定参照生成。
    - Rust `soda` release ビルド → `tools/perf/linux_paired_idle.py` で `idle`, `load`, `input-latency`, `layout-rpc`, `terminal-snapshot` の 5 シナリオを正式条件（`fixtures/perf/conditions.json`）で実行し、全マニフェストを `tools/perf/protocol.py validate` で検証、JSON 結果をアーティファクト保存（AC3）。
- **新規スモークスクリプト**: `scripts/smoke_linux_native_release.py`
  - `scripts/smoke_wsl_full_release.py` の全配布・更新・障害復旧検証をベースに、非 WSL ネイティブ Linux（`/proc/version` 非 WSL、`Xvfb` + `dbus-run-session` + AT-SPI）向けに整備。VOICEVOX CORE 実ランタイムが存在しない CI 環境では同梱 `share/sodashitsu/voice-core` アセットの展開・権限・SHA-256 照合に加え、`bin/soda-desktop-assistant` / `bin/soda-desktop-webview` / Node.js JS 拡張 / `sodactl` / 実 PTY / v1→v2 更新 / ポート競合復旧を検証する（VOICEVOX 実合成は未導入として誠実に区別し捏造しない）。
