# レビュー記録: 別機器の残るワークスペース・グラフ・予約・リモートデスクトップ導線（20261215-native-web-remote-operations）

## 独立最終レビュー R1（`2c14118e-e351-4ba9-a129-bd6eadbd4370`）
- **結果**: `FINDINGS: 2`（MUST 0・SHOULD 2・NIT 1）
- **指摘と対応**:
  1. **SHOULD-1**: `scripts/smoke_web_remote_operations.py` が遠隔 B PTY への入力のみ送り実行結果をアサートしていなかった → `.xterm-screen.first().click()` 後に `echo REMOTE_SSH_PTY_OK_99 > <pty_marker_file>` を実行し、JS・Python 双方で B 上のファイル生成と内容一致を明示アサートするよう強化。
  2. **SHOULD-2**: `graphVisible` がアサートされておらず AC2 文言と検証範囲にズレがあった → JS・Python 双方で `graphVisible === true` を明示アサートし、`requirements.md` AC2・`design.md` §3 step 4 を実検証内容に整合。
  3. **NIT-1**: `POST /api/v1/terminal-launch` の `3x 201 Created` も Python 側で明示アサートを追加。
- **再検証**: 強化版 `scripts/smoke_web_remote_operations.py` PASS（exit 0、所要 26s、`remotePtyEchoObserved: true`, `len(launch_201) == 3`, `graphVisible: true`, `pageErrors: 0`）。

## 独立最終再レビュー R2（`96d71293-891c-47b3-ab41-1ac35660249a`）
- **結果**: **`FINDINGS: 0`**（MUST 0・SHOULD 0・NIT 0）
- **判定**: 受入可（`T13.03.remote-operations` 受入 → **`T13.03` 全 12/12 完全受入**）。
