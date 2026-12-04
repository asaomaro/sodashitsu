# 検証記録

## T1 限定検証（root）

- 対象は main79616c6e 上の T1 未コミット差分。実UID、私有HOME/tmp/XDG、既存release target。作者はテストを実行していない。
- Web: 指定済みpnpm12.10.1の既存native binaryから、`pnpm --dir web exec vitest run tests/agent-observation.test.ts tests/client.test.ts` と `pnpm --dir web typecheck`。187件PASS、型検査PASS、15.231秒 exit0。ログ `.git/aidev-notification-fixtures/local-work-inspection-primary/agent-names-web-v3.{json,log}`。
- Web v1 はcorepackが指定と異なるpnpm12.26.0を選択し起動前失敗、v2は既存pnpmのパス指定誤りで起動前失敗。いずれも製品テストは未実行。v3で既存指定版のnative binaryを直接利用し解消。package設定変更は不要。
- Rust: `agent-names-rust-v1` は protocol no-default check、名前契約1件、graph名前2件、観測名前1件、実CLI3件、CLI引数1件、CLIgraph1件、TUI期限1件を順に確認済み。server限定試験は継続中。最終の終了コードと件数は完了後追記する。
- `cargo fmt -- --check` exit0。Webのtrailing whitespaceのみ除去。意味を変えない整形による全体テスト再実行は行わない。

正式smoke・配布物固定・利用者DOM/TTY確認はT3/test工程で一回実行する。

- Rust v1 完了: 11件PASS、no-default check PASS、386.317秒 exit0。server限定1件は7.44秒。ログ `.git/aidev-notification-fixtures/local-work-inspection-primary/agent-names-rust-v1.{json,log}`。T1の名前設定/競合/同像TTL再解決/旧UUID拒否/解除を確認。追加した実Web graph確認のfixture編集時刻はserverコンパイル開始14秒後だったため、そのassertまで確認したとは計上しない。最終fixtureの該当1件の再実行はT2で必要な次のserverコンパイルに併せる。T1既存限定ケースの合格とT3正式受入を区別し、単独の重複server再コンパイルを避ける。
