# 要件定義: WSL2で製品全体とデスクトップ待機をNode版と正式比較する（T11.02.wsl-full）

## 目的
`T11.02`（同条件のNode版とRust版のPSS・CPU・遅延比較）の残りマイルストーン `T11.02.wsl-full`（「WSL2で拡張・Python・UIを含む製品全体を正式比較する」、重み `1/10`）を受け入れる。同じWSL2ホストで、固定Node版 `176b20258b2082fa92b70abebc07e08e3023caef` と現HEADのRust配布バイナリを同じ有効機能で交互に動かす。次の3つを、旧design「性能予算」と `fixtures/perf/conditions.json` の予算で判定する。
- 製品全体のアイドルと端末出力負荷。サーバー、TUI、Node拡張、Python音声、ブラウザーのVue、デスクトップ待機を含む。
- ネイティブデスクトップの待機。立ち絵だけで、WebViewは閉じた状態。
- WebViewを閉じたときの終了時間。

受入済みのサーバー＋TUIの数値（`T11.02.idle` / `load` ほか）は、今のHEADで退行していないかを短時間で確かめるだけにする。受入をやり直すことはしない。

## 背景と出所
- AC14本文: `.aidev/works/20261115-native-sodashitsu/requirements.md:46`。全体PSS（通常Node拡張/Python/UI含む）≤1.05B。予備値や未測定を合格の代わりにしない。
- 予算の正典: `.aidev/works/20261114-rust-migration/design.md:274-293`、`fixtures/perf/conditions.json:42-56`。値は `productTotalRatio` 1.05、`desktopPssRatio` 0.6、`idleCpuRatio` 0.8、`idleCpuFloorPercent` 0.5、`webviewCloseSeconds` 5。機能差やOS対象の差がある場合は「比較不成立」として残す（design.md:293）。
- 製品全体の対象群の定義: `docs/migration/performance.md:42`。

## 利用者の決定（2026-12-16）
- 受入の測定範囲は次の4つ。起動と安定性はこのworkの対象外とする。
  - 製品全体のアイドル（1・9・32ペイン）
  - 製品全体の負荷（1・9・32ペイン）
  - ネイティブデスクトップの待機（ペイン0、WebViewを閉じた状態）
  - WebViewを閉じる操作
- ネットワークは、オフラインのpnpm storeに無い場合に限り、Node基準版の製品全体（Electron 45 のdesktop-assistantを含む）を作るためだけに使ってよい。
- Node基準版は `/workspaces/sodashitsu-main-live-assistant-agents` の `git archive 176b2025` を `/tmp` に展開して作る。手順は `.aidev/works/20261122-native-node-reference-calibration/build.md` に従い、製品全体まで広げる。成果物は `tools/perf/node_reference_artifact.py` で識別する。
- Rust側は現HEADのreleaseバイナリで固定し直す。そのうえでコアの退行を短時間で確かめる。

## 対象範囲
- マイルストーン: `T11.02.wsl-full`（`docs/migration/progress.json` の行 `T11.02`）
- 有効にする機能（両版で同じ条件。具体的な手順はdesign「測定構成」）:
  - サーバー
  - 操作用TUI 1つと、寸法を保つ管理接続 1本（受入済みのserver+TUI比較と同じ）
  - 承認不要な利用者設定の合成Node拡張 1つ（同じNode.jsバイナリ）
  - Python音声。同じvoice-core runtimeで有効にし、測定前に話者一覧の要求を1回完了させる（音声デバイスなし）
  - 固定のheadless Chromium 1つで開いたVue画面
  - デスクトップ待機（立ち絵だけで、WebViewは閉じた状態）
- 対象外: 起動・安定性の比較、外部エージェント、実スピーカーへの出力、他OS（`T11.02.linux-native` / `windows` / `macos`）、製品コードの変更
- 次の台帳の不整合も同じworkで直す: `T11.02.load` の根拠に `20261123-native-paired-linux-load`（予算超過の測定）しか載っておらず、実際の合格根拠である `20261123-native-single-pane-load-cpu` が抜けている。

## 受入基準
- [x] AC1（同じ有効機能と対象群）
  1. 各試行で、両版の有効機能（design「測定構成」の表）がそろっていることを照合する。
  2. 対象群は、サーバー・TUI・ブラウザー・デスクトップを起点に、子孫を固定の分類規則でroleに分けて確定する。roleは `tools/perf/protocol.py` の `product-total` / `native-desktop` の集合に従う。
  3. 採取の開始時と終了時でPIDと開始時刻の集合が変わった試行、分類できないプロセスがある試行、必須roleが欠けた試行は、失敗として保存する。
  4. 必須roleは次のとおり。
     - 製品全体: `server`、`tui`、`extension-node`、`web-browser`、`desktop`
     - デスクトップ待機: `desktop`
     - `voice-python` はdesign D1に従い、版ごとに実際に残るプロセスを記録する。
- [ ] AC2（製品全体のアイドル） — ※PSS 全条件通過（0.581×/0.658×/0.746×）、1 ペイン CPU 通過（0.750×）だが、9・32 ペイン CPU 超過（31.45%/55.81%）のため未達
  1. 1・9・32ペインそれぞれについて、各版3試行を交互の順で採る。1試行は60秒待機してから1秒間隔で180点を採る。
  2. 計18試行のすべてが有効であること。
  3. 各ペイン数で、Rustの製品全体PSS中央値がNodeの1.05倍以下であること。
  4. 各ペイン数で、Rustの時間加重平均CPU（論理CPU 1個を100%とする）がNodeの1.05倍以下であること。
- [ ] AC3（製品全体の負荷） — ※PSS 全条件通過（0.672×/0.693×/0.702×）、9 ペイン CPU 通過（0.840×）だが、1・32 ペイン CPU 超過（1.181×/1.081×）のため未達
  1. 1・9・32ペインそれぞれについて、各版3試行、計18試行を交互の順で採る。
  2. 各試行では第一ペインへ固定コーパス `fixtures/perf/ansi-load.bin`（1 MiB、SHA-256 `7608c029…cd45f`）を64 KiB/秒で送る。
  3. 各試行で、TUIに出力が流れ切ったこと（drain）と、ブラウザーへ最終マーカーが届いたことを確かめる。
  4. 各ペイン数で、PSS中央値とCPUがともにNodeの1.05倍以下であること。
- [x] AC4（ネイティブデスクトップの待機）
  1. ペイン0、WebViewを閉じた状態（`webviewOpen=false`）で、各版3試行、計6試行を交互の順で採る。1試行は60秒待機と1秒間隔180点。
  2. Rustのデスクトップ群のPSS中央値がNodeのElectron群の0.60倍以下であること。
  3. RustのCPUが max(0.8×Node, 0.5%) 以下であること。
- [x] AC5（WebViewを閉じたときの終了）
  1. Rustの `soda-desktop-webview` で、Vueにログインして実PTYの出力を表示してから閉じる。これを30回行う。
  2. 30回すべてで、閉じる操作からWebViewのhostとWebKitの子がすべて終了するまでの時間が5.0秒以下であること。
  3. 30回すべてで、閉じた後もサーバーと同じ `run_id` のPTYが動き続けていること。
  4. 30回すべてで、開き直してログインし直すと、同じPTYの出力が表示されること。
  5. これは絶対値の予算なので、Node版との比較は行わない。Node版で同じ経路を測らない理由も記録する。
- [x] AC6（固定し直しとコアの退行確認）
  1. 現HEADのRust releaseバイナリ（`soda`、`soda-desktop-assistant`、`soda-desktop-webview`）のsource commit、SHA-256、rustcを記録し、全測定で同じものを使う。
  2. 同じバイナリで既存の `tools/perf/linux_tab_idle.py` の短い採取（1・9・32ペイン × 3回）を行う。
  3. 合格の目安は、Rustのサーバー＋TUIのPSS中央値が受入時のNode値（166.66 / 149.46 / 171.88 MiB）の0.70倍以下で、CPUが max(0.8×受入時のNode値, 0.5%) 以下であること。
  4. 受入時のRust値（26.12 / 46.42 / 102.53 MiB、CPU 0.035〜0.039%）からの差を記録する。PSSが10%を超えて増えていた場合は、原因を調べる項目として残す。
- [x] AC7（記録と比較不成立）
  1. 固定Nodeの製品全体の成果物の識別、Rust成果物のSHA-256、共通の補助成果物（voice-core runtime、Chromium、拡張fixture、WSLg XWayland 表示環境 `DISPLAY=:0` / `GDK_BACKEND=x11`）の識別を記録する。あわせて、OS・CPU・電源プラン（前後のBalanced照合）・CPU割当、有効機能のハッシュ、全試行の生サンプル・PID・role・失敗を記録する。
  2. 全マニフェストを `tools/perf/protocol.py validate` の検査に通す。
  3. 生データはgzipで `evidence/` に保存し、展開後のSHA-256を `test-result.md` に記す。
  4. 機能差・OS差・起動不能で同じ条件にできなかった項目は「比較不成立」として理由とともに残し、数値を作らない。比較不成立が1つでもある場合は `T11.02.wsl-full` を受入にしない。
- [x] AC8（台帳・独立最終レビュー・統合） — ※AC2/AC3 未達のため `T11.02.wsl-full` は `remaining` を維持し、根拠補完・実測記録・独立レビュー・マージを実施
  1. 全ACを満たした場合だけ、`T11.02.wsl-full` を `accepted` にする。満たさなかった場合は受入にせず、結果と原因を利用者へ報告する。
  2. あわせて `T11.02.load` の根拠に `20261123-native-single-pane-load-cpu/test-result.md` を加える。
  3. `docs/migration/progress.{json,md}`、`docs/migration/performance.md`、親台帳を同期する。
  4. `python3 scripts/migration-progress.py --check` と前回JSONの比較、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通してから、作業ブランチをmainへmergeしてpushする。
