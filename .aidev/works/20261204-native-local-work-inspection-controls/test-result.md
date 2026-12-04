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

## T2 通常TUI — 検証済み

- root `cargo test --release --locked -p sodashitsu-tui --lib` **416 PASS / 88.844秒**（実試験2.45秒）。既存406件と新たな入力/remote拒否/型付きHTTP相関・有限error/採用・期限・描画の10件を含む。[receipt](evidence/t2-unit-positive-v1.json)
- 通常 `soda` / `sodactl` を同時にrelease build **PASS272.101秒**、source1888件 **8e99351420c1d3e7158c735b548033de317def7cf6c36fc4fa004bcd92255cc7** のまま固定。soda **530d439f5bbb3d798e4634e98578dfff76f1db190f92400a73efa7c585b51b93**、sodactl **5bcbdbc39c852aa893e9f3188232b2f61224a1f02b982afa82cea5a55bcbb7bb**。[build](evidence/t2-normal-build-v1.json) [pair](evidence/t2-normal-pair-v1.json)
- 実外TTY/内PTY・同session/PJで **13シナリオPASS**。引数なし/明示state-dirの基本2件（CLI、部分結果/診断、種類、本体/相対資料、縦横scroll、狭幅のEnter抑止、原run描画/ACKと新入力）は11.36秒。inspect取消3件はv2部分runの個別pass記録、残り8件はv3全通過29.487秒。後者はsource revisionだけの交代と明示更新、read中Esc/t/Ctrl+R、PJ ABA、元run交代、実物理接続再接続、CSI-u/連結read/paste/mouse/UTF8末尾の隔離。[個別結果と入力hash](evidence/t2-case-receipts-v1.json) [残8件](evidence/t2-real-boundaries-v3.json)
- 試験側の訂正を履歴に保持した。basic v1は132桁の見出しに長いprivate PJ全体を期待して失敗し、製品を変更せず私有temp接頭辞を短くした。boundaries v1はEscがVTの取消として処理された確認なしに保留返信を解放する試験順であり、取消成立を証明していなかったため、読取中画面と取消反映を実TTYで確認してから返信を解放する順へ変更。v2は取消3件通過後、明示更新後にも保持するfilterへexampleを再追記してNo matchesになったため、v3で試験helperが既存filterを消してから入力するよう訂正した。これらで製品sourceは変えていない。各失敗runの生出力を保持し、失敗run全体をPASSとして数えていない。
- **負対照**: `accepts` の前後Source stamp一致節だけを除去し、実際の製品 `apply_completion` へ前後revisionだけ異なる妥当な本文を与える試験を実compile。本文を誤採用してErrorにならず **FAIL / Rust101 / 71.571秒**。[生出力](evidence/t2-stamp-nc-v1.log) [receipt](evidence/t2-stamp-nc-v1.json)
- finallyでsource bytes/modeと1888件freezeを復元し、生成された変異unit executableも保存positiveへ原子的に復元、固定normal pairもSHA/mode一致。**同じ保存positive** d88192fdae4fcc6aca87fb21c573b037606e710c878094785a40aeb5c95a3da9 で参照6件再PASS0.055秒。[復元](evidence/t2-stamp-nc-restoration-v1.json) [同一positive](evidence/t2-same-positive-replay-v1.json)
- 独立Terra medium T2 R1 must0/should0/nit0、fmt check PASS。新規のQuit直前read=Noneに未読代入warningがあるが、Drop取消は有効で実際の動作不良ではない。他の既存warningと分けて保持する。T3の正式入口/手順/関連回帰、cross/fresh finalとコミット済み別worktree正式smokeはこれからで、work全体の受入・進捗加算はまだ行わない。

## T3 正式入口と初回結合・関連回帰

- `./scripts/smoke --tui-work-inspection` を恒久登録。通常CLIの実HTTP/PJ基線と **通常TUI 16シナリオ**を同一固定pairで全通過 **60.423秒**。部分ケース指定はsmoke旗が解除する。T2の13件にPJ解除→別PJ/明示更新、実viewer資格のlogout、UTF8の残りを端末復帰後に送る場合を追加し、run交代後も新runの描画/ACK・新receiptへの入力を確認した。[receipt](evidence/t3-registered-v1.json) [入力とcase一覧](evidence/t3-registered-inputs-v1.json)
- T3のRust変更はヘルプ2行だけで、既存コードとのbyte比較をrootが確認。CLI-only release build **PASS33.22秒**、`--help` 正常終了と両コマンド掲載を実確認。Sodaは機能sourceが不変のT2固定positiveを再利用し、CLIは **b15df418bab56d91c61ecb6f09424a44d56728a72fa6f8a8e3a27c36d93cfb9d** へ固定。[pair](evidence/t3-normal-pair-v1.json)
- 新しい通常CLIに対し保存済み参照実プロセス3試験を再PASS **4.727秒**。fmt check PASS **5.332秒**。1890件のsource **0844ab008d6baabaa9f4c0a00dc3fb3dcb4a8a82c641ccfa19704b0245ceeb09** は実行前後で一致。
- PJ/files/Gitの既存通常CLI38コマンドを含むworkspace検証10群（basic/project/edges/owner/ABA/disconnect/run/editor等）を同じpairで **PASS49.561秒**。私有namespace内の信頼loader写しはhostと同じbytesで、host metadataを変更していない。[receipt](evidence/t3-workspace-regression-v1.json) [host proof](evidence/inspection-t3-workspace-v1-host-loader-preserved.json)
- 会話固定・メモの通常CLI/担当paneとTUI9群10シナリオ（dirty detour/retired Quit含む）は **PASS93.049秒**。質問6種と通常の2ファイル送信/同run新入力は **PASS6.523秒**。既存の全体Rustテストを二重に流してはいない。[binding](evidence/t3-binding-regression-v1.json) [input](evidence/t3-input-regression-v1.json)
- 追加fixtureはroot事前点検で、PJ交換後にもHOME由来候補が残るためListを観測し、実viewer sessionを私有tapから観測する設定を起動前に有効にした。T3初回実行での失敗は発生していない。cross、コミット済み別worktreeの正式aidev smoke、fresh final、strictとmain統合はD7の後続工程としてこれから行う。
