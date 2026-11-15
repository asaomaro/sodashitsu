# 検証記録

## T1 scoped検証
- cargo test --locked -p sodashitsu-terminal: 50件成功（既存42 + current render8）、doc0。追加renderはUTF8全byte分割/履歴/alt/resize/reset、native cellとの全column比較、Arc不変/変更行、SGR/リンク、palette/modes/metadata、REP/UTF8/syncのsnapshot後続、global last-drop/再利用、観測失敗とquery所有独立、1000行scrollで現在rowだけ保持を確認。
- CARGO_TARGET_DIR=root/target cargo test --offline --manifest-path third_party/alacritty_terminal/Cargo.toml --lib stamp_tests: 3件成功（全mutator/clone/reads、overflow新identity、logical serde）。
- 同 --lib term::cell::storage::tests: 9件成功、Cell16bytes/provenance/COW/drop/unwind維持。
- cargo clippy --locked -p sodashitsu-terminal --all-targets -- -D warnings: 成功。
- cargo fmt -- --check: 成功（vendor再帰なし）。
- cargo check --locked --workspace --all-targets: 成功。
- 初回render試験の3失敗と修正理由はD3。未解決失敗なし。

## 未実施
T2/T3、cross/fresh final、実WS/WSS/PTY/release/外部smokeは後続。画像/各OS/正式製品性能の合格を主張しない。

## T2 scoped/実通信検証
- server default全体と最終WS変更後の関連targetsを合わせ44unique、auth_lifecycle feature test-support17、計61unique成功（同じ試験の再実行を重複計上しない）。default内lib17/auth_values6/binary1/panes6/runtime6/terminal_stream4/tls4。
- terminal_stream: 二接続/途中UTF8/色/idle sync/alt/resize/EOF、snapshot再接続/current run/old connection/入力header/logout、peer close正常handshake、未ACK client最大1 transaction→1013と別client/PTY継続。
- publisherのcurrent Arc共有/last observer wake/reap/last snapshot budget保持、budget失敗のobserverだけ閉鎖、sequence保持と同一view no-op、bounded JSON writerをlibで確認。
- cargo clippy --locked -p sodashitsu-server --all-targets -- -D warnings、cargo fmt -- --check、全target compile成功。
- sync期限のpublisher dirty hookとpeer Close reply flushはfix-only negative→exact source SHA/bytes restore→再buildpositiveをresearch/に記録。稼働環境不使用。
- ./scripts/smoke --server: 最新sourceで再buildしたrelease HTTP/WS+HTTPS/WSSの両process smoke成功。最初のTLS close失敗と修正はD6。
- T2 taskcheck R1 should1は文書の古い未実装表現。修正後のR2は0件。T3は追加境界/再起動とcommitted外部smoke/fresh final。

## T3境界確認
terminal_streamは7件成功。追加3件は通常server restart後のUUID保持/not_running/新run/旧CID・run拒否、別のvalid sessionのCID相互流用拒否、8購読上限/解除後再購読/future ACK1008/child継続。server uniqueは64、terminal50/kernel12と合わせ126。T3新testのclippy、workspace全target check/fmt成功。全体testを理由なく再実行していない。cross R1は0件。
