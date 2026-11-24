# 検証 · Claude Code の同じ場所への分岐

## 失敗の証跡

初回固定版 `88ed613a` の外部worktree。フックを報告した実PTYで確認は成功。直後に有効な起動を送ると、読み取りの同一run間隔で最初の観測が拒否された。

```text
ok agent fork: real hook and strict management preview
AssertionError: {'error': {'code': 'capacity'}, 'id': 7}
smoke: fail (exit 1)
```
