# 検証記録: 通常CLI/TUIの会話固定とメモ

## 実装前の基線（新機能の受入ではない）

製品base bb43022aと同じRust実装の固定normal pair（前work正式受入済みsoda f9b47d6a...、sodactl ef8054e8...）で既存work-memory入口を直接実行。private user/mount/net/pid・HOME/state/portのみ、buildなし。通常PTY/CLIフック→HTTPの固定/メモ/版付き更新/別pane分離/通常再起動/再固定/実体差替え拒否が通過。この環境でstable directory handleを含む既存基盤が使えることを確認した。新しいnormal binding/memo CLI/TUIはまだ実装していない。[receipt](evidence/baseline-work-binding-v1.json)

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-work-binding-primary/run-private-command-v1.py python3 scripts/smoke_pane_invocation.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v2/sodactl --work-memory
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native agent report smoke passed: two real panes, official Claude and Codex input, local HTTP, cross-pane denial and normal restart
native work binding smoke passed: real PTY and CLI, configured project, local authentication, durable revision and clear, physical replacement denial, normal restarts
native work memory smoke passed: actual PTYs and hooks, create, versioned update, independent panes, restart, rebind and physical replacement denial

```

## 失敗の証跡

この実装前基線では失敗していない。

## 未検証の穴

新しい通常CLI/TUIと確認意図の前段保護、関連回帰/負対照/正式smoke/最終レビューは後工程で行う。

## 実装前sourceの固定

- rootが全製品source1878件のSHA-256とmodeを取得。`source-freeze-before-t1-v1.json`のSHA-256は`0192ca4a0cc65c215a8df8d5d1c7d0b73871dc6474ff7e68b6612a94f6530943`で、前work正式配布のt4-v4と完全一致。上流文書だけが変更されており、新機能の受入件数には加算しない。
