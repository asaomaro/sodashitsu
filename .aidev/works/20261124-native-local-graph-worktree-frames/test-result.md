# 試験結果 · Git worktree の囲い

## 通常配置応答とVueの型

ドメイン70件、Vueの単体162件、実Gitと通常管理WebSocketの1件が通過した。配布Vueは厳密に型検査してビルドした。実Gitの本体と異なる二つのlinked worktreeの現行代表を囲い、同じworktreeの別名と通常workspaceを含めない。Vueは未知の所属、重複、非有限値、内枠無し・内枠を含まない外枠を拒否し、一部未配置は受理した。ログは `/tmp/soda-worktree-frames-t1-{rust,web,live}.log`。

```text
test result: ok. 70 passed; 0 failed
      Tests  162 passed (162)
test runtime::ws::graph::tests::worktree_topology_tests::local_worktree_topology_uses_real_git_in_the_management_arrangement ... ok
```

## 描画の幾何

厳密型検査とVue単体163件を通した。ノードと内枠、内枠と外枠が同じ余白を使い、最小幅と集合の空の扱いを共有する。ログは `/tmp/soda-worktree-frames-t2-web.log`。

## 実Gitと実Chromiumの負の対照

旧配布版 `9edef83e` の実Chromiumは本体・linked二つ・別名と普通のworkspaceまで作ったあと、外枠が無いため同じ試験で失敗した。

```text
Error: expect(locator).toBeVisible() failed
Locator: getByRole('dialog', { name: '連携グラフ', exact: true }).locator('[data-graph-worktree]')
Expected: visible
Timeout: 8000ms
Error: element(s) not found
```

配布版 `5ac24c3e` で同じ入口を実行。縦に動かす初回試験は外側の別workspaceと衝突して元の位置へ補正されていた。確定移動を空いている右側へ変更し、実Chromiumで仮移動と取消、別の物理接続での確定、代表交代、狭い一覧の通常PTYを確認した。ログは `/tmp/soda-worktree-frames-acceptance.3SgQZr/` の `negative.log`、`diagnostic.log`、`focused-r2.log`。
