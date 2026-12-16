# タスク計画: WSL2で製品全体とデスクトップ待機をNode版と正式比較する（T11.02.wsl-full）

## タスク
- [x] T1: 現 HEAD Rust バイナリ固定＋コア短時間退行確認、および固定 Node `176b2025` 製品全体ビルド（Electron 45 / web 含む）と起動可否確認
      AC: AC1, AC6, AC7
      対象: `/tmp/soda-node-reference-*`（隔離ビルド、リポジトリ外）, `.aidev/works/20261216-native-wsl-product-total-perf/{decisions.md,evidence/core-idle-sanity.json.gz}`
      検証: `sha256sum target/release/{soda,soda-desktop-assistant,soda-desktop-webview}`, `tools/perf/linux_tab_idle.py`（既定 5s/20 点・1/9/32 × 3 回）, `tools/perf/node_reference_artifact.py` 識別 JSON 生成, Electron 45・`soda-desktop-assistant`・合成拡張・`voice-python`・headless Chromium の WSLg `DISPLAY=:0` 起動確認
- [ ] T2: 製品全体（待機・負荷）・デスクトップ待機・WebView 閉鎖の採取スクリプトと単体試験の実装、および `--quick` 事前確認
      AC: AC1, AC2, AC3, AC4, AC5, AC7
      対象: `tools/perf/linux_paired_product_total.py`, `tools/perf/linux_webview_close.py`, `tools/perf/test_linux_paired_product_total.py`
      検証: `python3 -m py_compile tools/perf/linux_paired_product_total.py tools/perf/linux_webview_close.py`, `python3 tools/perf/test_linux_paired_product_total.py`（フル長合成マニフェストでの `tools/perf/protocol.py validate` 通過確認を含む）, `python3 tools/perf/test_protocol.py`, 各スクリプトの `--quick` 実行（実起動・role 分類・drain・閉鎖動作確認）
- [ ] T3: コミット済み候補での正式測定実行（製品全体アイドル 18 試行・製品全体負荷 18 試行・デスクトップ待機 6 試行・WebView 閉鎖 30 回）と生データ保存・検証
      AC: AC1, AC2, AC3, AC4, AC5, AC7
      対象: `.aidev/works/20261216-native-wsl-product-total-perf/evidence/*.json.gz`, `.aidev/works/20261216-native-wsl-product-total-perf/test-result.md`
      検証: 電源プラン前後 Balanced 照合、`tools/perf/protocol.py validate` 全マニフェスト通過、予算判定（1.05 / 0.60 / 0.80・0.5% / 5.0s）、展開後 SHA-256 記録
- [ ] T4: 進捗台帳（`T11.02.wsl-full` 受入および `T11.02.load` 根拠補完）・`docs/migration/performance.md`・親台帳同期、独立最終レビュー、マージ
      AC: AC8
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/performance.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261216-native-wsl-product-total-perf/{decisions.md,test-result.md,review.md}`
      検証: `python3 scripts/migration-progress.py --check --previous <base>`, 独立最終レビュー（`FINDINGS: 0`）, `./scripts/aidev verify --strict`

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作・計測契約 | 確認する試験 |
| --- | --- | --- |
| `tools/perf/linux_paired_product_total.py` | 製品全体・デスクトップ待機の PID/role 分類、開始・終了 PID 一致検査、マニフェスト生成、drain 照合 | `python3 tools/perf/test_linux_paired_product_total.py`（合成フル長 `protocol.py validate` 含む）, `--quick` 実起動確認, T3 正式 `protocol.py validate` |
| `tools/perf/linux_webview_close.py` | `soda-desktop-webview` 閉鎖時間計測、WebKit 子回収確認、PTY 継続・再接続確認、マニフェスト生成 | `python3 tools/perf/test_linux_paired_product_total.py`（合成 30 試行 `protocol.py validate` 含む）, `--quick` 実行（3 回）, T3 正式 30 回計測 |
| `docs/migration/progress.{json,md}`, `docs/migration/performance.md`, 親 `tasks.md` | 進捗集計整合、`T11.02.load` / `T11.02.wsl-full` 根拠参照 | `python3 scripts/migration-progress.py --check --previous <base>`, `./scripts/aidev verify --strict` |
