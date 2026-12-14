# レビュー記録: Windowsの端末版でメディア・質問・通知を使う（T9.03.windows）

## 独立最終レビュー（R1）
- **対象**: `feature/native-windows-tui-media` vs `main` (`bdbfc9b7`)＋T3 更新一式
- **確認項目**:
  - `crates/tui/src/lib.rs` の `#![forbid(unsafe_code)]` 維持、`crates/tui/src/bin/soda_tui.rs` の `win_clipboard::read_text()` RAII ガード・UTF-16 有界読取（64K units）
  - サーバー返却 POSIX パス検証（`is_safe_posix_server_path`）と `upload_dropped_file` のファイル名・16 MiB 上限・`URL_SAFE_NO_PAD`・応答上限・HTTP ステータス対応
  - 終了コード境界（0/1/2/3）、16 MiB+1 有界ファイル読取、`clipboard-paste` の初回確定 `Snapshot` → `writer.ack` → 4 KiB チャンク送信＋`IncomingFrame::Reply` 照合、`questions`/`answer` WS プロトコル、`notices` HTTP 取得
  - 実 Windows 11 `soda-tui.exe`（PE `MZ`, SHA-256 `186a7febd1a7f06f476ae707892077648f349087659f1f0b36831daf41dcf207`）での全 8 項目スモーク・標準 `aidev smoke`（17/17 PASS）・台帳同期（`T9.03.windows` のみ受入、既存 `"note"` 保持）・非対象範囲（`T9.03.macos`・Kitty/Sixel ネイティブピクセル描画）の明記
  - レガシー Node.js 互換層・初回移行コードの非混入
- **指摘**:
  - MUST: 0
  - SHOULD: 0
  - NIT: 作業ツリーに残っていた無関係な `crates/tui/src/connection/workspace_organization.rs` のフォーマット差分をコミット前に `git checkout --` で復元済み。

FINDINGS: 0
