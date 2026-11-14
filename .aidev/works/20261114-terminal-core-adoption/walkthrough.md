# レビューガイド: 端末状態コア

最初にdocs/terminal-core.mdで有限入力の段階範囲と製品未接続を確認する。今回の成果をlive MirrorやANSI serializerとして接続してはいけない。

1. tools/compat/terminal/kernel.patch: upstreamに対する3hookのみ。大量のvendor sourceはsource hashで監査し、独自logicはこの差分から読む。
2. crates/terminal/src/lib.rs: effective寸法/予算の事前検査、Poisoned、COW checkpoint、restoreで各operation後に応答を排出して最後に未取得分だけ復元する。
3. view.rs: inactiveをswapせず観測。owned projectionは共有URIのcopy増幅を8MiB事前検査で拒否、借用viewは保持。
4. tests/compat.rs/known-differences.json: 47case×2profileの差が増減したら失敗。各38一致/9残差はactive診断projectionの結果であり全面互換率ではない。
5. test-result.md: 217workspace tests/全13外部worktree smoke、fix-only負対照2件、原典/owned hash・全byte再採取。

型サイズ・予算をRSS削減率と読まない。full ANSI/query/metadata/images/live/PTY/OSは次workへ継続する。remote未設定、push/PRなし、人間レビュー未実施。
