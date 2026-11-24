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

## 固定候補の全対象試験

固定候補 `adf6585d` の配布物は `5ac24c3e` で作った同じ製品ソースと資産を使用した。Web厳密型検査、Web単体163件、Rustドメイン70件、実GitとRustサーバー8件、実Chromium48件が通過した。計289件。旧配布版の負の対照を最終テストでも再現した。

初回の再構築はRustの試験バイナリのリンク処理がBus errorで止まった。不要となった隔離ツリーと同じ作業で作った旧試験バイナリを片付け、同じ固定候補でもう一度走らせた。二回目は固定版のaidev smokeがすべて進んだ。

```text
      Tests  163 passed (163)
  48 passed (5.2m)
test result: ok. 70 passed; 0 failed
test result: ok. 8 passed; 0 failed
1c713a712390685bc56708d002d58260afa5843fcf3e0ddb8a66345b2892a069  soda
c0f93aa7c41525814fc3b9a33253d209443f49c50de4b0ae99d446dad7412cf5  web/dist/assets/app.js
3c8b5659abdcfa479a5a844eed354e0d0b6372f9401f6be627a18079802e092c  web/dist/assets/app.css
smoke: pass (exit 0)
```

生ログは `/tmp/soda-worktree-frames-acceptance.3SgQZr/` の `exact-r2.log`、`negative-exact.log`、`linker-first.log`。
