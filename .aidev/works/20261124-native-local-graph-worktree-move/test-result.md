# 試験結果 · Git worktree 外枠の一括移動

## 失敗の証跡

固定 `a759c73b` の初回試験。外枠の仮移動、Alt、取消、確定の相対位置、別のChromeへの反映を通過。別画面の競合で、他画面の仮位置だけを見てマウスを放したため、相手の確定より先に本人の保存が通る順番があった。

```text
expect(locator).toBeVisible() failed
Locator: getByRole('dialog', { name: '連携グラフ', exact: true }).getByText('別の画面で配置が変更されました。現在の位置を確認してください。')
Timeout: 8000ms
```

他画面の確定改訂を受け取るまで自分のドラッグを保持してから放し、当該要求への `revision_conflict` を観測するよう試験を修正した。
