# 検証記録 — 追加指示の物理接続と引き渡し

## T1

Rustのタスク値とSDK計108件、Node SDK14件、TypeScript型検査、サーバーの静的検査が通過した。専用要求との3対象の相関、本文あり・空の応答、JSONで展開した64 KiBの本文と上限超過、未知の欄、引受と本文の診断からの除外を検証した。両SDKは元の受付に `delivering` を受け入れる。

## T2

サーバーのタスク関連61件が通過した。Bで同じActor、元の引受、現在のプロジェクトと元のアプリ、確定済みのAのrunを確認し、空の応答と一回だけの本文移動を区別した。実際に二つの要求を重ね、先に完了した一件から受付時点の本文と指示IDを取得。元の拡張は同じIDの `delivering` を確認し、再要求でも本文を再取得できなかった。別Actor、閲覧Actor、誤った引受またはrun、物理PJの置換と復元後の旧依頼を拒否した。

## T3

Aの現行の通常ログインとPinを使うRelayの対象1件が通過した。別ログイン、WebSocket経路、古いPinを拒否し、同じrealmの新しい物理接続では前の引受値を拒否した。

開発ビルドの実OpenSSHで、最初に受理した64 KiBを一度だけ取り出し、同じ要求の次の応答は空だった。二件目はBの実SDKが `delivering` を観測してから、A側の読取りを行わずに切断した。同じrealmで再接続した後の取得は拒否された。別Actor、異なるrun、一般HTTP経路、置換されたPJも拒否され、起動済みPTYの追加入力は0バイトだった。

## 配布用ビルドの受け入れ

コミット `9c642f708ff4a26ae57bfba3ba608dd9f3f13d64` から、独立worktree、専用target、隔離HOMEで実行した。タスクの型57件、サーバーのタスク61件、起動7件、Relay2件、Rust SDK11件の計138件、Node SDK14件、実OpenSSH・通常ブリッジの各1件が成功した。元の設定52入口をバイト単位で復元し、外部の追跡対象に変更はなかった。

|受け入れ基準|結果|
|---|---|
|AC1|専用チャネルと通常ログイン・Pinを使用し、別の通常ログイン、通常HTTP、異なるActor、引受、run、PJを拒否した。|
|AC2|実OpenSSHで、同じ指示の本文は一回だけ。受理後のファイルを編集しても当初の64 KiBを返した。試験用の要求クライアントが応答を読む前に、Bの実SDKから確定を確認した。そのクライアントが応答を読まずに切断し、同じrealmの新接続からは再取得できなかった。B側の送信時刻は観測していない。|
|AC3|元の拡張は同じ指示IDに対して `queued` と `delivering` を取得できた。公開する応答に本文、引受値、Aの内部IDは含まれない。|
|AC4|試験用クライアントの実OpenSSHで本文取得と読まずに切断する場合を確認した。別のA/B結合試験ではAのRelayの認証・Pinと空の応答を確認。実Rust/Nodeと通常ブリッジの実プロセスを使用。AのPTYへの追加入力は0バイト。|

[出力ログ](external-machine-operator-transfer.log)と[集計](external-machine-operator-transfer.json)を保存した。

## 最終レビューの回帰試験

旧実装は専用取得のDebugにAのrunを出した。通信の同じUUIDを相関に使いながら、要求・応答の診断を伏せる。

```text
running 1 test
test machine_operator::tests::take_prompt_correlates_the_run_and_bounds_an_escaped_snapshot ... FAILED

failures:

---- machine_operator::tests::take_prompt_correlates_the_run_and_bounds_an_escaped_snapshot stdout ----

thread 'machine_operator::tests::take_prompt_correlates_the_run_and_bounds_an_escaped_snapshot' (921642) panicked at crates/tasks/src/machine_operator/tests.rs:380:5:
assertion failed: !format!("{request:?}").contains(&id(3).to_string())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    machine_operator::tests::take_prompt_correlates_the_run_and_bounds_an_escaped_snapshot

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 44 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-tasks --lib`
```

最初の物理PJの読み取りが終わった時点で一時停止し、ディレクトリを置換してから再開した。旧実装は本文を返した。修正では応答が本文を取得してから、送信側に渡す前にBの物理PJと現在の元アプリ・Actor・引受・runを再照合する。

```text
running 1 test
test runtime::tasks::hub_tests::take_operator_prompt_never_returns_the_body_after_a_delayed_project_change ... FAILED

failures:

---- runtime::tasks::hub_tests::take_operator_prompt_never_returns_the_body_after_a_delayed_project_change stdout ----

thread 'runtime::tasks::hub_tests::take_operator_prompt_never_returns_the_body_after_a_delayed_project_change' (924958) panicked at crates/server/src/runtime/tasks/hub_tests.rs:2008:5:
body escaped the formerly observed project
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::tasks::hub_tests::take_operator_prompt_never_returns_the_body_after_a_delayed_project_change

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 771 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後にRustのタスク型・SDK108件とサーバーの引き渡し3件を実行した。Debugにrunが出ず、初期照合後にPJを置換した場合の本文が公開されず、旧PJを戻した後も同じ指示は取得できなかった。

## R2の配布用再検証

製品 `79c850721e6c4904aea514d125e392c436202350` の独立worktreeで、対象Rust32件、Node SDK14件、実OpenSSH1件、通常ブリッジ1件が成功した。最初の照合後に物理PJを置換した場合の拒否、runのDebugからの非表示、一回だけの64 KiB、空の二回目、要求側が応答を読まない切断と同じrealmの再接続拒否を再確認した。設定52入口をバイト単位で戻し、外部worktreeの追跡ファイルに変更はなかった。

[再検証ログ](external-machine-operator-transfer-r2.log)と[集計](external-machine-operator-transfer-r2.json)を保存した。
