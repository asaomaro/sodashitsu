# 検証記録

## T1 限定検証（root）

- 対象は main79616c6e 上の T1 未コミット差分。実UID、私有HOME/tmp/XDG、既存release target。作者はテストを実行していない。
- Web: 指定済みpnpm12.10.1の既存native binaryから、`pnpm --dir web exec vitest run tests/agent-observation.test.ts tests/client.test.ts` と `pnpm --dir web typecheck`。187件PASS、型検査PASS、15.231秒 exit0。ログ `.git/aidev-notification-fixtures/local-work-inspection-primary/agent-names-web-v3.{json,log}`。
- Web v1 はcorepackが指定と異なるpnpm12.26.0を選択し起動前失敗、v2は既存pnpmのパス指定誤りで起動前失敗。いずれも製品テストは未実行。v3で既存指定版のnative binaryを直接利用し解消。package設定変更は不要。
- Rust: `agent-names-rust-v1` は protocol no-default check、名前契約1件、graph名前2件、観測名前1件、実CLI3件、CLI引数1件、CLIgraph1件、TUI期限1件を順に確認済み。server限定試験は継続中。最終の終了コードと件数は完了後追記する。
- `cargo fmt -- --check` exit0。Webのtrailing whitespaceのみ除去。意味を変えない整形による全体テスト再実行は行わない。

正式smoke・配布物固定・利用者DOM/TTY確認はT3/test工程で一回実行する。

- Rust v1 完了: 11件PASS、no-default check PASS、386.317秒 exit0。server限定1件は7.44秒。ログ `.git/aidev-notification-fixtures/local-work-inspection-primary/agent-names-rust-v1.{json,log}`。T1の名前設定/競合/同像TTL再解決/旧UUID拒否/解除を確認。追加した実Web graph確認のfixture編集時刻はserverコンパイル開始14秒後だったため、そのassertまで確認したとは計上しない。最終fixtureの該当1件の再実行はT2で必要な次のserverコンパイルに併せる。T1既存限定ケースの合格とT3正式受入を区別し、単独の重複server再コンパイルを避ける。

## T2 CLI限定検証

- `agent-names-cli-t2-v1`: protocol agent_start 1、actual alias 2、actual named_start 5、既存start 3、prompt 5、monitor 4、keys unit 2、start引数1の23 unique Rust PASS。通常配布CLI release build PASS、93.547秒 exit0。shared protocol/managementとCLIは実行中source freeze、server作者は別範囲を継続。ログ `.git/aidev-notification-fixtures/local-work-inspection-primary/agent-names-cli-t2-v1.{json,log}`。配布CLIは `.git/aidev-notification-fixtures/agent-names-primary/candidate/sodactl`、識別は同cli-manifest.jsonに一度記録。serverは未検証。
- Web通常配布buildも9.671秒 exit0（型検査/Vite/display）。`agent-names-web-build-v1.{json,log}`。T1のcommitted Web sourceをbuild済みで、serverの次の通常配布buildがこれを埋め込む。T2のためにWeb全試験を繰り返していない。

## T2 server限定検証

- `agent-names-server-t2-v1` はprotocol agent_start 2件、server named_start 4件、agent_keys_tests 5件、shell_start 3件、outer timeout 1件、fork preview 1件の計16件PASSまで確認。T1の追加graph assertも5件内で最終ソースから実行しPASS。server通常配布buildは同runner内で継続中。全16件とCLI23件でprotocol1件が重複するためT2は38 unique Rust、T1の名前case再実行1件も引くとwork内は現時点48 unique Rust。未実行の正式smokeを加算しない。
- rootのT2全Rust fmt check exit0。現在ソースはfixed、T3準備はscripts/docs/browser testに限定。T2をこの限定試験とtaskcheck0でコミットし、通常配布build/正式smoke/全AC/fresh finalはwork最終までに完了する。

- server runner最終: 401.018秒 exit0、通常Soda build PASS。ログ `.git/aidev-notification-fixtures/local-work-inspection-primary/agent-names-server-t2-v1.{json,log}`。最終shared sourceに対する通常CLIも `agent-names-shipping-cli-v1` でbuild。固定pairはcandidate/manifest.jsonの一度記録したSHA/sizeを参照し、T3以降の実経路はこのpairで実行する。

## T3 準備

- smoke_cli_agent_names.py / smoke_terminal_agent_names.py のAST構文検査と `sh -n scripts/smoke` exit0、新しいbrowser spec/configを含むWeb型検査 exit0。新fixtureの本実行はまだ行っていない。
- `./scripts/smoke --agent-names` を通常smokeCommandsへ登録。固定pairでCLI→実TTY→served Vue DOMを一巡し、正式一回の結合として外部committed worktreeから実行する。新たな汎用検証基盤や新しいbackground proc走査は追加していない。
