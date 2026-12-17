# Decisions: native-final-acceptance (`T12.01` / `T12.02`)

## D1: 現時点の対応環境での製品完成と未実測境界の誠実な維持（2026-12-17 ユーザー承認）
- **背景**: 本環境（Linux WSL2/X11/Wayland + Windows 11）で実施可能な 204/225 段階（`63.56/67 = 94.9%`）をすべて受入した時点で、残存は macOS 実機（14 段階）・非 WSL Linux ネイティブ実機（4 段階）・T12 最終受入/同期（3 段階）となった。
- **ユーザー判断（2026-12-17）**: 「現時点の対応環境で完成させます。TypeScript版も実機確認は同様にできていません。」
- **決定**:
  1. `T12.01.product-acceptance`・`T12.01.final-review`・`T12.02.final-sync` を、現時点の対応環境（Linux WSL2/X11/Wayland + Windows 11）における製品完成として統合照合・独立最終レビュー・GitHub 最終同期し受入する。
  2. 未実測の macOS 実機（14 段階）および非 WSL Linux ネイティブ実機（4 段階）は、`AGENTS.md` / `docs/migration/policy.md` の誠実性原則に従い `docs/migration/progress.json` で `status: "remaining"` のまま保持し、受入済みへ捏造しない。

## D2: 別 worktree での最終統合スモーク
- **判断**: `AGENTS.md` の「コミット済みの差分を別 worktree で起動するスモークテスト」に従い、`main` 最新コミット `d0fab590` を `/tmp/soda-final-smoke` に detached worktree 展開し、既存リリースバイナリ（`SODA_TEST_FIXED_BIN_DIR`）で `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke 20261115-native-sodashitsu`（17/17 本）を実行して検証後、worktree を即時削除した。
