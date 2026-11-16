# 独立点検

## tasks R1
plugin_sdk_tasks_doccheck CHECK: ok/FINDINGS: 0。凍結scope内の5task/対象/依存/AC/検証・親結合への引継ぎを内部点検。

## タスク点検ログ

- T1 R1: plugin_sdk_rust_taskcheck CHECK: ok/FINDINGS: 0。strict AppCall共有/typed accessor/current run-key-version-instance/共通更新と実stdio契約を独立点検。34SDK＋stdio1unique pass、3selected negatives指定FAILED/exact復元、clippyalltarget/fmt pass。初回fixture起因greenは数えずD2/raw保持。

- T2 R1: plugin_sdk_node_taskcheck CHECK: ok/FINDINGS: 0。同型strict AppCall/exact bigint/budgets/immutable accessorと実Node例を独立点検。Node24/26各47＋stdio1=48unique、strictTS pass、4selected negatives/指定FAILED/exact復元。初回既存codec fixture env不足はraw保持、既存peer指定で解消。追加探索1。

- T3 R1: plugin_cli_parse_taskcheck CHECK: ok/FINDINGS: 0。strict CLI入力/UUID/target/派生instance/params制限、local-network dispatchと共有URL/CA/HTTP最小consumerを独立点検。40unique＋復元11unit、3negative/exact、clippy/fmt pass。現在結果DTO/厳格header-status-correlationと故障/TLS契約はT4。

- [must][conv:agents!] T4 R1 plugin_cli_network_taskcheck: known-ID読取の404/認証失効/通信断/不正応答がeffect:noneになり、参照先の未実行を誤って示す（operations/network.rs:164/197、operations.rs:92）。読取自体の非mutationと参照先の実効果を分ける必要がある。実CLI回帰を先に修正前コードで失敗確認し、known読取失敗をunknownへ修正してR2へ。

- T4 R2: plugin_cli_network_taskcheck CHECK: ok/FINDINGS: 0。known-IDの送信前/HTTP拒否/transport/不正応答/runtime/stdout失敗で参照先unknownを保持する修正と実回帰を再点検。CLI52＋TLS1、T4negative7/指定FAILED/exact復元、clippy/fmt pass。

- [must][conv:-] cross R1 plugin_sdk_cli_cross: Node AppCall検査の再encodeは改行を6byte、Rust current hostは2byteとして数えるため、ホストが受理したparamsをNode側で予算超過と誤拒否する（app.mjs:11/24、json.mjs:91、apps/types.rs:133）。actual host wireのbyte範囲を入力に同じ予算を検査し、readonly accessorで再encodeによる別サイズ判定をしない修正と実回帰を行う。

- cross R2: plugin_sdk_cli_cross CHECK: ok/FINDINGS: 0。実host byte span/freeze/WeakSetとtyped accessor、Rust/Nodeの改行/指数表記・exact全体上限・新規raw params上限を新しい規則として再点検。SDK35/Node48/CLI52＋stdio2＋TLS1=138unique、cross3追加で20valid negatives/指定FAILED/exact復元。
