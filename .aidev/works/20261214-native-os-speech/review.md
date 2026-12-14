# レビュー記録: OS の音声で読み上げて停止する（T10.03.os-speech）

## 独立最終レビュー（R1）
- **対象**: `feature/native-os-speech` vs `main` (`ba0d1675`)＋T3 更新一式
- **確認項目**:
  - `unsafe` ゼロ、RFC 4648 Base64 符号化による PowerShell 注入防止、Linux 固定 argv（シェル非経由）
  - 有界入力検証（本文 1..=4096 UTF-8 バイト・制御文字検査、音声名 1..=128 バイト、rate -10..=10、volume 0..=100、timeout_ms 1000..=120000）および終了コード境界（0/1/2）
  - `--out-wav` の事前検査（親ディレクトリ存在・非 symlink、対象パス非存在・非 symlink）と停止／失敗／空ファイル時の削除、停止・タイムアウト時の `child.kill()` + `child.wait()` 確実回収
  - Windows 11 実機 `soda-desktop-speech.exe`（PE `MZ`, SHA-256 `3b3c6c2bb771a75a4815e43c2f22734e97243b0e1b7c932e286eaef18916ce13`）での SAPI 音声一覧・実デバイス再生・途中 `stop` 停止（0.029 秒・残留 `powershell.exe` 0 件）・非無音 PCM WAV（125,004 バイト）・既存非上書き保護・Linux 両入口の誠実な `backend_unavailable` 返却
  - 標準 `aidev smoke`（17/17 PASS）・台帳同期（`T10.03.os-speech` のみ受入、既存 `"note"` 保持）・ドキュメント（macOS / VOICEVOX / 録音の非対象明記）・レガシー互換非混入
- **指摘**:
  - MUST: 0
  - SHOULD: 0
  - NIT（記録のみ・非ブロッキング）: WAV タイムアウト時の部分ファイル削除と子プロセス stderr の扱い。

FINDINGS: 0
