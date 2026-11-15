# 調査: 未使用旧拡張artifact

## root確認 / 実装アンカー
- A1: host src/config/{mod,fields,schema,unicode}.rs、src/approval.rsとprotocol/src/raw_json.rs。旧command/UTF16/JS duplicate/列挙順/日付/retentionを再現する未使用6file。先行workでlib export/Cargo feature解除、全consumer compile成功。module先頭/構造/旧schema/getterと専用試験をroot直読。現行 registration/trust/json/launchへ実行依存なし。
- A2: fixtures/extensions/{config-approval,controller,flow-control,launch-environment,requests,stderr}.json。全crates/scripts/docs/toolsをrg照合し、config-approvalはA1だけ、controller/requests/stderrはcurrent consumerなし。flow-controlはflow_rate::original_bucket_oracles/flow_outbox::original_queue_traces、launch-environmentはlaunch_environment::old_posix_environment_oracleだけが試験consumer。JSONのsource/expectedの旧oracle構造を確認。scripts/generate-launch-oracle.mjsも原典TSから採取する専用tool。
- A3: flow_rate.rsの通常invalid/rollback/fractional試験、flow_outbox.rsの通常7試験、launch_environment.rsのraw OS試験は保持。production flow/rate.rsとlaunch.rs::build_environmentをroot直読し、現行機能の手製入力/期待値を置く。runtime behaviorは変更しない。persist/src/lock.rsの冒頭は旧Node説明だが通常のnative lock/lease処理なのでcommentだけ更新。
- A4: scripts/smoke::--contractsは旧tools/compat/check.pyとperf固定入力を実行する旧入口。aidev current smokeCommands13には含まれない。入口を削除し旧台帳docs/migration/contracts.mdを廃止予定の非受入記録とする。tools/compat/check.py/entries.mjsは廃止fixtureを参照するが親T3でtools/compat全体を削除するためここでは書換/再生成しない。perf protocol/sample/参考Node測定は通常同条件性能比較用として保持。
- A5: docs/{compat,native-json,extensions-rpc,extensions-state,extensions-registration,extensions-trust}.mdとdocs/migration/{progress,contracts}.md、親tasks。未使用sourceの物理削除済みと残る端末/tools/T3範囲を同期。過去work履歴は不変更。

## 実装時の注意
通常のNode/native実行・有界queue/permit・credential環境除去・native crash lease・保存/取消/承認は削除しない。旧dataの変換/reader/fixture再生成は行わない。dead source削除で新しい動作やデータ構造は生じない。製品RAM削減を測ったとは扱わない。

## 検証
native環境/flow試験、native registration/trust/Store/controller必要scope、全consumer compiler/host clippy/fmt、root inventory audit。現在のaidev13smokeは既存正常入口のまま、committed外部で起動。旧source oracle/checkerは実行しない。sourceの修正前後挙動は不変更のため新規regression-fix負対照は不要。
