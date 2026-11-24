# 試験結果 · Claude Code の同じ場所への分岐

## 読取り専用の可否確認

実際の通常管理WebSocketとPTYで、現行の所属、未報告、不正なUUID、余計な要求項目と誤ったrunを確認した。同じ端末、同じ前面プロセスグループで、最初の実プロセスが報告したあと終了し、次のClaudeが報告を送らない状態を作った。可否確認は最初の実行のUUIDを返さず、現在の報告元が違う状態を返した。応答は短いUUIDだけを含み、可否確認はセッションの構成を書き換えなかった。

既存の会話の読取り、履歴からの再開、通常報告、子の自動連携も含めて8件が通過した。生ログは `/tmp/soda-fork-preview-actor.log` と `/tmp/soda-fork-preview-adjacent.log`。

```text
test runtime::panes::hub::topology::tests::reports::fork_ws::fork_preview_reads_only_the_current_local_run_and_report ... ok
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1320 filtered out; finished in 4.49s
```

## 報告したプロセスの実際の作業場所

通常管理WebSocketから可否を取得した。元のシェルが存在するまま、Claudeの実プロセスだけが入ったディレクトリを消すと、可否が `working_directory_unavailable` に変わった。別の場所やシェルの作業場所へ暗黙に落ちない。続けて同じグループに未報告の別プロセスを立ち上げる対照も通過した。生ログは `/tmp/soda-fork-preview-directory.log`。

## 子の作業場所とシェルの準備

実サーバーで管理WebSocketの資格を使い、報告を送ったプロセスが入っているディレクトリへ子PTYを作った。元のrunと異なる子のrunを受け取り、同じ場所でシェルが前面に静止したことを確認した。元のrunは続き、通常の自動連携線は増えず、同じ元を二重に予約すると拒否した。ログは `/tmp/soda-fork-child-exact.log`。

## 失敗の証跡

初回固定版 `88ed613a` の外部worktree。フックを報告した実PTYで確認は成功。直後に有効な起動を送ると、読み取りの同一run間隔で最初の観測が拒否された。

```text
ok agent fork: real hook and strict management preview
AssertionError: {'error': {'code': 'capacity'}, 'id': 7}
smoke: fail (exit 1)
```

## 配布版と現行の会話・場所

固定 `8b856e8f` の外部worktreeで `./scripts/aidev smoke 20261124-native-local-agent-fork-claude`。配布の `soda` と `sodactl` を使う実PTYの3項目とRustの対象・周辺13件が通った。実際のフック、確認直後の起動、資格と厳密な要求、引用符を含む実行ファイルのパス、物理cwdと引数、元と子の通常入力、空のグラフ線、消えたcwdの拒否を確認した。外部worktreeのログは `/tmp/soda-agent-fork-acceptance.AItElU/exact-r2.log`。

Rustの実PTY試験では、子の準備中に同じClaudeプロセスが次の会話を報告するとそのUUIDで起動する。元のディレクトリを切り替えた場合は送信前に中止し、空の子を閉じる。その後、切替先を削除しても起動しない。同じ前面グループでClaudeプロセス自体を入れ替えた場合の拒否も確認した。

### 対照

- 起動が未実装の固定 `adf6585d` では、配布版の試験でフックと可否確認が通り、有効な `agent_fork_start` を送るとWebSocketが閉じた。ログは `/tmp/soda-agent-fork-release-negative.log`。
- 同じ固定候補の外部worktreeだけで起動引数を最初の会話UUIDに戻すと、実PTYに `16be46e5…` が届き、`5efc90f9…` が必要な試験が失敗した。ログは `/tmp/soda-agent-fork-acceptance.AItElU/control-stale-session.log`。
- 同候補で元のcwdの再照合を送信前の二段から外すと、作業場所を切り替えた実PTYで `cancelled` を期待する試験に `launched` が返った。ログは `/tmp/soda-agent-fork-acceptance.AItElU/control-source-cwd.log`。

## 再レビューに向けた実PTY試験

同じ報告UUIDの異なる実体の対照は、Claudeとして認識される親がもう一体を子として起動した最初の構成で、外側が同じ実体として検知された。二体が同じ前面グループの兄弟になるように修正し、両方が生きた状態で旧報告世代の送信許可が失効することを確認した。保存待ち中に受け取ったPTY入力の記録は書き終えてから名前を公開するよう、フィクスチャも修正した。

```text
left: ""
right: "input-while-saving\n"
assertion failed: matches!(prior.publish_report_to_run(...), Err(crate::runtime::agents::Failure::Changed))
test result: ok. 13 passed; 0 failed
```

二つの通常WebSocketで二重起動を受け付けず、保存待ち中のキーを元PTYに送ること、同じUUIDを別実体が報告したときの古い証明の失効、失効した会話と実runの交換、利用者が操作した子、実書込み後に受領を失ったときの `outcome_unknown` と子の保持を観測した。詳細は `/tmp/soda-fork-review-r2-rust{,-full,-siblings}.log`。
