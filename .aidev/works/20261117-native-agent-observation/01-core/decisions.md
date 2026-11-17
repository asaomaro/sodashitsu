# 実装補足

## D1: root pinを最初のowned workerで遅延作成する
- 観測しないpaneで定周期IOも初期proc IOも起こさないため、Pty/Probe構築は空OnceLockの共有だけとする。実sampleでclosed/deadlineを検査しowned rootのproc directoryをpin、同じrunの後続sampleで保持する。proc IO中のSource/master等の共有Mutex保持は無い。root作成前後のclosed検査と既存leader reap前closedで、終了済み数値PIDへの再接続を防ぐ。
- root自身のexecはPTY所有を失わせない。root checkはpin/birth/session/tty/親の同一性、担当candidate checkはさらにexe inodeを照合する。担当のexe変更は新identityとして後続Trackerへ渡す。観測間に起きた同一binary/同一引数での再execなど、証拠の残らない交代を検出済みとは主張しない（親designの未観測交代の限界）。
- argv0は有限prefixから最初のNULまでのbasenameだけ保持。引数や絶対pathの再帰探索/保持/公開をしない。名前は真正性/実行権限の証明ではない。型のprivate raw材料はSerialize/Debugを持たない。
- T2 R1補足: rootの初回candidateをancestor mapへ再利用するとexec後の子前面で古いexeを再照合してしまう。Rootのcached Processを非公開化し、pinしたdirectoryをdupして現在のexe付きcandidateを別途作る。固定されたroot所有証拠と可変の実行ファイルを同じmap値として使わない。actual shell→bash exec→sleep jobの回帰を追加した。

## D2: current native footer/busyのgutter
- Rootが[Codex ui_consts](https://raw.githubusercontent.com/openai/codex/main/codex-rs/tui/src/ui_consts.rs)、[footer](https://raw.githubusercontent.com/openai/codex/main/codex-rs/tui/src/bottom_pane/footer.rs)、[status row](https://raw.githubusercontent.com/openai/codex/main/codex-rs/tui/src/status_indicator_widget.rs)を直読し、live/footerの2列gutterとtimer/任意hintを確認。footer/busy行のleading ASCII spaceを許すが、current prompt/cursor位置/余剰行/未知表示は既存の限定を維持する。actual private VT couplingと字下げ回帰/変異をT3点検へ含める。実CLI/モデル/アカウントは起動しない。

## D3: T4の工程配分
- T4の実装は恒久smoke/example/文書。crossはcoding末尾、committed別target smokeはtest、fresh finalはreviewで消化する。coding承認時にT4を未checkのまま残し、review完了でcheckする。docs/test-onlyは単独taskcheckに加算せずcrossで点検し、子review後は02-runtimeへ自動前進する。

## D4: アンカー照合の追加
- codingのunplanned_lookupsは2。T2で既存fixtureを`tests/process.rs`と見込んだが既存のintegrationは`tests/linux.rs`、T3でcurrent task kindの正典`crates/tasks/src/kind.rs`を追加照合した。scope/APIは再決定せず、未変更の資料としてRootが読んだ。
