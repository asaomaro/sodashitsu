# テスト結果 · LinuxでCodexの会話を新しいworktreeへ分岐する

## T1 · Gitの確認と子の起動

- 対象のRust分岐テスト12件と、現行の報告元・前面を確認する実PTYの管理WebSocketテスト1件が通過した。
- 配布用バイナリで同じ場所とworktreeが同じ確認IDを持つことを確認した。元のCWD、会話UUID、Git HEADの変更で古い確認を拒否し、子やブランチは増えなかった。引用符を含む元のサブディレクトリから分岐すると、新しいworktreeのルートが子のCWDと `--cd` の一引数に入り、起動は1回だった。元の未コミット変更・indexを保ち、実PTYの準備、通常入力、分岐元注記を観測した。
- Codexの同じ場所の実CLI・TUIと、Claude Codeの同じ場所の実CLIが通過した。
- 確定旧配布版 `39fbb1fe` は `wrong_engine` で拒否し、Gitと子に変更は0件だった。同じ旧版では新しい共通確認を求めるスモークが次の検査で失敗した。

```text
    assert worktree["status"] == "available" and worktree["preview_id"] == current["preview_id"]
AssertionError
```
