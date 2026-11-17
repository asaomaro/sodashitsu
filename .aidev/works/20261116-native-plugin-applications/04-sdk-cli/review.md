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

## 正式review R1: root一次照合
- requirements/designと子04の凍結scopeを照合。AC1の作者consumer、AC4/5/6の現在DTO/実stdio/CLI契約を満たし、親AC3/Vueや実SDK-authority/API/CLI/servedVueの全結合を子のfake transport成功で代替していない。
- 正確性/規約一次照合: Rustはpure AppCall共有、Nodeは実host byte範囲と同じ値/予算。native current schema/UUID/typed key、実register key/version/current instanceと共通表示更新を確認。Node accessor/freeze/WeakSetは値の印で認可ではない。CLIは現在cookie/TLS/strict endpoint結果と固定known ID・no WS偽装/no mutation retryを確認。known読取unknownと現在state候補hintの非保証を手順へ記載。
- 価値適合: Node通常JS実行とRust処理方針を維持。不要な変換reader/Entry shadow/初回移行code無し。作者本文/u64を固定診断やNumberへ暗黙変換しない。原repo/実state不変更、恒久22設定exact復元・外部tracked cleanを確認。
- evidence: 固有138・20selected negative、初期compile/env/green・再実行を区別。別Node版やrelease再実行を件数へ水増ししない。現在手順/作者例/CLI文法は実コードへ照合、otherOS/正式資源/残providerを未完了として保持。未解決root指摘0。fresh finalは後続追記。

- [must][conv:-] 正式review R1 plugin_sdk_cli_final_review: Rust SDK app.call decoderは約8MiBの共通parse後にfrom_valueするため、元の受信行70KiB超過が空白除去で見えなくなる（codec.rs:425/460、apps/event.rs:47）。Node/共有AppCall::parseと同じ個別raw上限を適用する。R1はmust1/should0/nit0、codingへ差し戻し。

## 正式review R2
- root: 共有CALL_BYTESを元の受信lineへ適用し、他event枠/個別native値検査を維持する修正とexact70KiB/+1回帰を一次照合。Rust全36/実例・committed修正2smokeを確認し、Node/CLIはproduct不変更の証拠を再利用。
- plugin_sdk_cli_final_review CHECK: ok/FINDINGS: 0。26a4563..7b852daの修正差分と回帰/復元を独立再review。R1must1解消、未解決must/should/nit=0。139unique/21selected negatives、親全結合と05UIは未完了のまま継続。

## 正式review R3 2026-11-17T01:30:33.443758+00:00
plugin_cli_parent_recheck CHECK: ok/FINDINGS: 0。親D4の修正差分だけをfresh contextで点検。post-attempt全HTTPerrorのunknown、実record effect/presend入力/CA/known読取/UUID/exitcode/no replayを確認。CLI全52、修正前/単一保護negativeの指定FAILED・exact復元、committed別target HTTP12/TLS1 GO。既存139uniqueのまま、negative22。T4/cross上限はresetせず正式reviewで受け入れ、親統合へ戻る。

## 正式review R4 2026-11-17T01:53:35.604713+00:00
plugin_cli_parent_recheck CHECK: ok/FINDINGS: 0。test-only修正1行を点検。SDK indexが参照するapp.mjsを同じfiles配列からmanifest/data双方へ同梱し、実user/project packaged Rust/Node2ケースとcommitted外部同2ケースのGOを確認。製品コード不変更、141unique/negative22。親testの1〜15GOは再利用し16〜23へ戻る。
