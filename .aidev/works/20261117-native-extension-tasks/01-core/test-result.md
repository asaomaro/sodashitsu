# 検証記録（coding中）

## T1: current値とargv
`cargo test --offline -p sodashitsu-tasks`: unique 10 passed/0 failed（primary.log）。clippy all-targets -D warnings、cargo fmt -- --check成功。正規のCLI実起動/実agent/modelは無し。

負対照は t1/negative.json と各raw log。exact key拒否、64KiB prompt上限、cancel_allowed整合検査を一保護ずつ外し、毎回実cargo rebuildから指定named testがFAILEDになることを確認。finallyでsourceをbyte完全復元しSHA記録、全変異終了後にcurrent primaryとclippyを再実行。変異中に他の編集/build/review無し。

実Controller/Source/権限/保存/process/作者UIの全結合は02/03と親testへ残る。10件を別実行や後続に重複加算しない。

## T2: pinned snapshotとowned IO
新規task lib17と既存task values10、既存artifact lib23+values13が全件成功。新taskとしてunique27（T1の10を重複加算しない）、artifact36は回帰。clippy両crate/all-targets -D warningsとfmt成功。t2/primary.log/clippy.log。

重要負対照6: snapshotとpinned cwdのroot identity、UTF8、directory CLOEXEC、caller取消、active2上限、shutdown actual join。各raw logとnegative.jsonに実named FAILED/exit/SHA復元を記録。cwd-cloexecの最初の案は対象platformに無いAPIでcompile失敗し、負対照件数に含めない（cwd-cloexec-compile-attempt.log）。同保護だけを安全APIでCLOEXEC解除して実named failureを確認した。

primary初回はlate directory testが準備直後のactive counterを実blocking entryと誤認して失敗（primary-initial.log）。testの実closure入口に観測barrierを設け、実作業が開始したことを待ってからcaller取消するよう修正。その後全scoped suite成功。製品処理は変更しない。単なる再実行の成功を根拠にせず観測条件を直した。late resultでは実directory payloadのweakが開始済みIO中に生存し、終了後に消えることを確認。

実native PTY probeは親research-probesへ記録済み。T2のprocess確認は隔離CommandによるcwdとCLOEXECだけで、actual Controller/Hub/保存/PTYの統合を代弁しない。

## T1 follow-up: 更新無しでもcleanup失敗を報告
rootがpersist/src/operation.rs:94 settlement と panic_and_cleanup_preserve_target_effect を直読し、cleanup flagとtarget effectが独立であることを確認。新しいprecommit_cleanup_failure_is_reportable_without_target_replacementテストが修正前に実named FAILED（t1/cleanup-effect-before.log）、修正後にvalues unique11 passed/0fail（cleanup-effect-current.log）、clippy成功。新規1件を含むtask全体のuniqueは28（lib17+values11）、artifact回帰36は別。旧guardによる実失敗を証拠にし、compile失敗で代替しない。

## T3: 背景pane pure plan
新task_operations8 passed/0fail、doc compile-fail2 passed（既存AppEdit1+新TaskPane1）。既存domain30（7+6+7+10）は初回実行で全件成功し、製品source変更無しのため繰り返さない。新規受入は8+TaskPane doc1=9、既存30+doc1は回帰。現在domain union40/0fail、clippy all-targets -D warningsとglobal fmt成功。

初回の新depth testはroot nodeをdepth0と想定してfixture自体を範囲外に構築し失敗（primary-initial.log）。既存validate::layoutの呼出とsession::layout_depth_boundaryの一次sourceを照合し、root depth1である実際の定義に合わせ、最大有効depthのfixtureを作るよう1行修正。productを緩めず、実行すべき新case8とdoc2だけを再検証（primary.log/docs.log）。

負対照4はbackground focusの変更、project一致検査の無効化、zoom解除の欠落、Domain検証の迂回。各実named FAILED、byte完全復元とSHAはt3/negative.json/raw logs。変異中に他編集/build/review無し。

Core sliceの新規unique合計37 = task lib17+values11+domain task8+新compile-fail1。回帰はartifact36+domain既存31、再実行/compile-attempt/skipは加算しない。実server/権限/保存/process/SDK/UIは未結合。
