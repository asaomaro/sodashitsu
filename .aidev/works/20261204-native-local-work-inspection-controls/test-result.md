# 検証記録: 通常CLI/TUIの規約・スキル参照

## 実装前の基線（新入口の受入ではない）

通常HTTPの既存参照は配布sodaと実session/WS/PJ・私有資料・通常再起動でPASS。新CLI/TUIはまだ実装していない。source1885件SHA/mode前後一致、旧TS/実state/実資格/稼働サービス不変更。

```text
$ smoke_work_inspection.py FIXED_SODA
native work inspection process smoke passed: actual session/WS PJ, fixed private sources, metadata/read/resource, fixed errors, normal restart, fresh IDs and joined shutdown

```

## 失敗の証跡

この基線では失敗していない。

## 未検証の穴

新しい通常CLI/TUI、原文と表示・結果採用/取消、実TTY/通常CLI・負対照/復元・正式外部smoke/cross/fresh最終は後工程で行う。実アカウント・新しいSSH参照・非Linuxは対象外。

## design中の基線追加（新入口の受入ではない）

Source stampを使う候補設計について、読み取り一時WSがそれ自体でSourceを進めないことを実配布で3回確認した。根拠の私有probeとSHAをevidenceへ保存。

```text
actual pre/post Source stamps around transient state_read WS: [[3, 3], [3, 3], [3, 3]]
native work inspection process smoke passed: actual session/WS PJ, fixed private sources, metadata/read/resource, fixed errors, normal restart, fresh IDs and joined shutdown

```

## T1 author受領とroot事前点検

Terra medium著者はT1範囲だけ編集しSTOP、実行なし。rootが全sourceと統合fixtureを読み、通常caseでready receiverを即破棄していた試験側の不備を修正した（receiverをcase scopeまで保有）。製品挙動の不具合として数えず、これから固定して実行する。T2著者は準備のみでSTOP、別の私有CLI fixture準備は製品を変更しない。

## T1 通常CLI — 検証済み

- root実行 `cargo test --release --locked -p sodactl --bin sodactl --test work_reference_cli --test work_binding_cli --test server_client --test cli` は **111件PASS**（95+3+4+5+4）、69.063秒。既知plugin_managedの3失敗は今回は対象外で再実行していない。正常cookie/origin/明示null、CRLF/TAB/日本語と原文SHA、C1/BidiのJSON escape、厳密DTO・要求相関、期限、有限status/code、実SIGINT・要求一回を観測した。[receipt](evidence/t1-cli-tests-positive-v1.json)
- 既存受入済みsoda（今回server/TUIコード変更なし）と今回CLIを固定し、通常認証・実WS/PJのHTTP基線、再起動、通常CLIのproject get→Codex一覧/本文/資料→Claude→Codex再取得、旧ID拒否、実ファイル変更拒否と復元、PJ解除を**PASS 0.778秒**。参照だけではprivate sourceのbytes/modeと候補実行印が変わらない。[fixture](evidence/cli-http-fixture-v2.py) [receipt](evidence/t1-real-http-positive-v2.json)
- 私有fixture v1は最後のPJ解除後readにwork_staleを期待して失敗した。既存serverのprune→current record検索では旧catalogueが非currentとなってwork_not_foundになることをrootが再照合した。製品は変更せずfixture v2だけ期待を訂正した。v1の生結果を保持し製品不具合として数えない。[v1 raw](evidence/t1-real-http-positive-v1.log)
- 固定source **1887 files / 1ec1ead8764869ef4e7273a34c7c46a6a758216cc849d0cc00978bc4d92e2255**。保存済みCLI **d92dfbbc7e6d01751fedb92b1f731562dc4fe9ead8aeedbd03dd43156049b1f0** 12553464 bytes/0700、保存参照test **97327e24641774a423d77fa67ec4e2eb4de3d95ead04d76ebc91a96c036edab7**。[manifest](evidence/t1-positive-manifest-v1.json)
- **負対照**: read replyのitem_id照合一節だけ除外し、同じrelease targetで実CLIを再compile。型・SHA・catalogue/pathは妥当でitemだけ異なる応答を成功終了してしまい、狙った実プロセスassertが **FAIL / Rust101 / 24.067秒**。[生出力](evidence/t1-cli-item-nc-v1.log) [receipt](evidence/t1-cli-item-nc-v1.json)
- finallyで製品source bytes/modeを正確復元、1887件のfreeze一致、生成された通常CLI/同out binary/参照testも保存positiveへ原子的に復元した。**同じ保存positive testとCLI**で3件再PASS（4.746秒）。[復元](evidence/t1-item-nc-restoration-v1.json) [同一positive](evidence/t1-cli-same-positive-replay-v1.json)
- `cargo fmt -- --check` PASS 6.584秒。独立Terra medium T1点検R1 must0/should0/nit0。mainUSAGE/利用者手順、両TUIとの結合・正式外worktree/cross/fresh finalはT3で扱う。work全体のAC受入・進捗加算はまだ行わない。
