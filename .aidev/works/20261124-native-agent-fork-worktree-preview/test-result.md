# 試験結果 · worktree分岐の事前確認

- [x] AC1。固定配布版の現行hookと実PTY、通常管理接続、不正なrun・余分なcwdを拒否。RustのWebSocket試験で、公開直前にログアウトした接続を閉じ、結果が届かないことを確認した。
- [x] AC2。実Gitのメインとlinked worktree、異なる作業ディレクトリと共通名、HEADなし、破損HEAD、未コミット2件と不明、同名と階層衝突、同じスラグの競合、Gitの登録だけ残った場所を観測した。
- [x] AC3。親PTYの通常入力と状態の照会を、Gitの状態子プロセスを保留中にも確認した。参照、index、作成先の一覧、保存したpane構成は照会で変わらなかった。
- [x] AC4。固定 `47acb729` の配布版で実Git・実PTY・通常管理WebSocketを確認した。機能を持たない固定旧候補 `98620bc5` は最初の照会を正常に返さず接続を閉じた（close 1008）。処理を持つ旧候補 `03768043` では、Gitが作成を拒否する階層と登録済みパスを利用可能と返すことを確認した。

    ok worktree preview: physical cwd, unborn HEAD, refs, path and slug collisions, dirty count, no writes, real PTY input
    test result: ok. 8 passed; 0 failed

固定配布 `/tmp/soda-fork-final-scopes.fevCmn/exact.log`、Rust `/tmp/soda-fork-worktree-preview-review-fix.log`、旧候補の独立再現 `/tmp/soda-fork-independent-review-03768043.log`。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の実サービスでも、確認時に候補が返る一方で作成はGitに拒否されることを再現した（`/tmp/soda-ts-fork-proof.qBxRgZ/typescript-replay.log`）。
