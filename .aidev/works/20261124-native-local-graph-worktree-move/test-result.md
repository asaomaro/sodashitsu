# 試験結果 · Git worktree 外枠の一括移動

## 失敗の証跡

固定 `a759c73b` の初回試験。外枠の仮移動、Alt、取消、確定の相対位置、別のChromeへの反映を通過。別画面の競合で、他画面の仮位置だけを見てマウスを放したため、相手の確定より先に本人の保存が通る順番があった。

```text
expect(locator).toBeVisible() failed
Locator: getByRole('dialog', { name: '連携グラフ', exact: true }).getByText('別の画面で配置が変更されました。現在の位置を確認してください。')
Timeout: 8000ms
```

他画面の確定改訂を受け取るまで自分のドラッグを保持してから放し、当該要求への `revision_conflict` を観測するよう試験を修正した。

## 負の対照

外枠表示までの固定配布版 `adf6585d` には、同じ実Gitの外枠と停止中の子が出た。見出しからAltでドラッグしても三つの子の表示座標は `[0, 0, 0]` の差のままで、同じChromium試験が仮移動で失敗した。ログは `/tmp/soda-worktree-move-render-negative-exact.log`。

## 受け入れの結果

固定候補 `9e8a8d3f` と、同じ製品コード・資産の固定配布版 `a759c73b` を使用した。厳密型検査と生成資産の一致、Rustドメイン88件、Vue単体144件、実Chromium48件が通過した。

実Gitの本体と二つのlinked worktreeの全ペインを、稼働・停止を含めて仮移動した。ズームとAlt、取消、別workspaceへの無影響、一要求・一改訂での確定、もう一画面の表示とフォーカスを確認した。自分の仮移動中に別画面の確定した変更を受けると、古い要求にサーバーが `revision_conflict` を返し、古い移動が再送されず、両画面の確定位置が揃った。代表の交代、狭い画面から選んだ端末での実入力も通った。

```text
test result: ok. 88 passed; 0 failed
Tests  144 passed (144)
48 passed (5.4m)
smoke: pass (exit 0)
```

生ログは `/tmp/soda-worktree-move-domain.log`、外部worktreeの `/tmp/soda-worktree-move-acceptance.HIBUSt/{exact.log,exact-r2.log}`。

## 最終レビューの修正

配置改訂が同じまま別画面の所属ペインが閉じる対照を加えた。修正前は `Invalid` でVueの再読込へ進まなかった。修正後は外枠指定の移動に `Conflict` を返し、個別の移動では以前の不正入力の判定を使う。Rustのドメイン88件が通った。

```text
left: Err(Settings(Invalid))
right: Err(Settings(Conflict))
test result: ok. 88 passed; 0 failed
```

ログは `/tmp/soda-worktree-move-member-closed-negative.log` と `/tmp/soda-worktree-move-domain-r2.log`。

修正版の固定 `5e909d79` を別worktreeでビルドし、型と埋め込み資産の一致、対象のVue単体144件、実Chromium3件を再検証した。配布版の外枠、個別枠とカードの通常経路の3件が通り、aidev smokeは成功した。ログは `/tmp/soda-worktree-move-acceptance.HIBUSt/review-exact.log`。
