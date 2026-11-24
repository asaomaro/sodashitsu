# テスト結果 · Webの連携グラフの自由配置

最初の固定版では、単体156件とChromium26件が成功し、従来のChromium 3件の改訂番号の固定値が初回自動配置の確定と一致しなかった。

```text
[6/29] tests/graph-links.spec.ts:692:1 › withdraws untransmitted preflight and preserves pending draft until the user decides
  1) tests/graph-links.spec.ts:692:1 › withdraws untransmitted preflight and preserves pending draft until the user decides
    Expected: 0
    Received: 1
[7/29] tests/graph-links.spec.ts:725:1 › reads committed state on the same and a new physical socket without replaying delayed changes
  2) tests/graph-links.spec.ts:725:1 › reads committed state on the same and a new physical socket without replaying delayed changes
    Expected: 1
    Received: 2
[8/29] tests/graph-links.spec.ts:766:1 › an endpoint closed between the settings read and topology refresh disappears from both rows and choices
  3) tests/graph-links.spec.ts:766:1 › an endpoint closed between the settings read and topology refresh disappears from both rows and choices
    Expected: 1
    Received: 2
  3 failed
    tests/graph-links.spec.ts:692:1 › withdraws untransmitted preflight and preserves pending draft until the user decides
    tests/graph-links.spec.ts:725:1 › reads committed state on the same and a new physical socket without replaying delayed changes
    tests/graph-links.spec.ts:766:1 › an endpoint closed between the settings read and topology refresh disappears from both rows and choices
  26 passed (3.3m)
smoke: fail (exit 1)
```
