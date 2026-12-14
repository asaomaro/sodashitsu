# 判断記録: Windowsの端末版でメディア・質問・通知を使う（T9.03.windows）

- **サーバー返却 POSIX パスの Windows 検証**: Linux/WSL2 上の `soda serve` が返す保存パス（`/tmp/.../clipboard-images/...`, `/tmp/.../dropped-files/...`）は Windows の `Path::is_absolute()` で `false` となるため、`crates/tui/src/connection/clipboard.rs` に POSIX セグメント検証（`/` 開始・`..` 禁止・制御文字禁止・上限長検査）を導入し、Linux・Windows 双方で安全に検証した。
- **Win32 クリップボード RAII**: `crates/tui/src/bin/soda_tui.rs` で `OpenClipboard(null)`・`GetClipboardData(CF_UNICODETEXT=13)`・`GlobalLock` を RAII ガードで囲み、`GlobalUnlock` / `CloseClipboard` を確実に実行した。`crates/tui/src/lib.rs` の `#![forbid(unsafe_code)]` は維持している。
- **質問購読とワンショット CLI の責務分離**: `sodactl ask` はサーバー側に `question_subscribe_text` 購読者が存在する場合に質問を保持するため、実機スモークでは独立した購読 WS を張った上でワンショット `soda-tui.exe questions` / `answer` が実 `sodactl ask` を完了させる経路を検証した。
- **非対象範囲の明示**: `T9.03.macos` およびネイティブ端末ピクセル描画（Kitty/Sixel）は本 work の対象外とし、`docs/windows-release.md` へ明記した。
