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
