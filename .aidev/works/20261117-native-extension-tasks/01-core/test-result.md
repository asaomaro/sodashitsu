# 検証記録（coding中）

## T1: current値とargv
`cargo test --offline -p sodashitsu-tasks`: unique 10 passed/0 failed（primary.log）。clippy all-targets -D warnings、cargo fmt -- --check成功。正規のCLI実起動/実agent/modelは無し。

負対照は t1/negative.json と各raw log。exact key拒否、64KiB prompt上限、cancel_allowed整合検査を一保護ずつ外し、毎回実cargo rebuildから指定named testがFAILEDになることを確認。finallyでsourceをbyte完全復元しSHA記録、全変異終了後にcurrent primaryとclippyを再実行。変異中に他の編集/build/review無し。

実Controller/Source/権限/保存/process/作者UIの全結合は02/03と親testへ残る。10件を別実行や後続に重複加算しない。
