# レビュー結果: Windowsで画面取得する（T10.03.windows-capture）

## Round 1（独立最終レビュー `88db74a8-99ec-488f-87a1-803be5d016b4`）
- 判定: **CHANGES_REQUESTED**（MUST: 1 / SHOULD: 1 / NIT: 1）
  1. [MUST] `wnd_proc` の `WM_COMMAND` で `&mut AppState` を保持したまま再入可能な `GetSaveFileNameW` / `ShowWindow` を呼んでいたエイリアシング UB。
  2. [SHOULD] `AppState` で同一選択の 1 回限定（`CaptureError::Used`）が永続化されておらず、更新なしで 2 回目の `"取得"` が通る問題。
  3. [NIT] `GetDIBits` 呼び出し前に `SelectObject(mem_dc, prev)` でビットマップを DC から外すこと。
- 対応: `GWLP_USERDATA` を `Box<RefCell<AppState>>` 化し、`ShowWindow` / `GetSaveFileNameW` 前に借用を解放・`WM_PAINT` を `try_borrow()` 化、`choice_used` を `AppState` へ保持して `smoke_windows_screenshot.py` に 2 回目取得拒否検証を追加、`SelectObject` を `GetDIBits` の前へ移動、さらに `WS_VISIBLE` 初期化レースを修正し再ビルド・Windows 11 実機再検証（PASS）を実施。

## Round 2（独立修正再レビュー `c40aef98-4ab4-469d-afd3-91a22e244409`）
- 判定: **APPROVED**
- 指摘件数: **FINDINGS: 0**（MUST: 0 / SHOULD: 0 / NIT: 0）
- 確認内容: R1 の全指摘および `WS_VISIBLE` 初期化レース修正が正しく解消され、実機スモーク（`exeSha256: adc20ca3...`）・書式・単体テスト・ドキュメント・台帳同期（`T10.03.windows-capture` のみ `accepted`）が整合していることを確認。
