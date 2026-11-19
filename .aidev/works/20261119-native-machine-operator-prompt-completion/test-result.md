# 検証記録 — 追加指示の入力結果

## T1

Rustのタスク値とSDK109件、Node SDK14件、TypeScriptの型検査とサーバーの静的検査が通過した。専用の結果は固定の三種類。応答の4対象を完全に一致させ、内部runと引受値を診断から伏せる。不明と失敗を両SDKで同じ状態として検査した。

## T2

サーバーのタスク関連63件が成功した。同じ物理Actorと引受、現在のPJ、確定済みrunと引き渡し済みの指示IDを検査し、同時報告の先に確定した一件だけを保持した。引き渡し前、別Actor・run・指示、二度目の報告は拒否された。元の拡張が三種類の確定を取得し、切断後も保持した。引き渡し後で報告が無い場合は切断後に不明を返し、物理PJを置換すると履歴を失効させ、戻しても再公開しなかった。

## T3

開発用の実OpenSSHで、Rust SDKから `sent`、Node SDKから `failed`、引渡し後に報告がない切断から `unknown` を照会した。Nodeの確定結果は専用応答を読む前に旧回線を閉じても取得でき、同じrealmを再開した新しい物理接続から同じ結果は受理されなかった。別Actor、違う指示、引き渡し前、二回目、通常HTTPを拒否した。AのRelay結合2件で通常ログインとWebSocket経路の区別も確認した。実SSHの確定値は試験用クライアントによる報告で、AのPTYへの追加書込みは無かった。

## 配布用ビルドの受け入れ

製品 `5dec6c604b0a2d7c8bcc293c9f3e4c2b2f238de4` の独立worktree、専用target、隔離HOMEで、Rust141件、Node SDK14件、実OpenSSHと通常ブリッジ各1件が通過した。設定52入口をバイト単位で復元し、外部worktreeの追跡対象に変更はなかった。

|受け入れ基準|結果|
|---|---|
|AC1|元の実Actorと引受、作業先・依頼・run・指示、引き渡し済み状態を確認。一回の報告を受理し、別Actor、同realmの別接続、異なるrun/指示、引き渡し前、重複を拒否した。|
|AC2|実Rust SDKは `sent`、実Node SDKは `failed`、Bは未確定切断後に `unknown` を返した。元アプリの状態に本文、引受、Aの内部IDは含めない。|
|AC3|確定済み応答を読む前に要求側を切断しても、同じ元アプリから確定の状態を照会した。物理PJの失効後は確定を含めて照会を拒否し、元の名前に戻しても復活しなかった。|
|AC4|試験用の実OpenSSHクライアントで報告を送り、Bの実SDKで状態を観測した。専用応答の送信時刻や本物のAの入力結果はこの試験では扱わず、AのRelayは別の結合試験で確認した。通常ブリッジの回帰も通過。|

[配布用ログ](external-machine-operator-completion.log)と[集計](external-machine-operator-completion.json)を保存した。

## 最終レビューの回帰試験

既存の観測停止を使い、終端確定は最後の物理観測の位置、履歴照会は最初の観測の位置で待機した。待機中に物理PJを置換すると、旧実装は両方とも成功した。

```text
running 2 tests
test runtime::tasks::hub_tests::finish_operator_prompt_rejects_a_project_replaced_at_the_final_check ... FAILED
test runtime::tasks::hub_tests::finish_operator_prompt_requires_the_handoff_and_keeps_the_result_after_disconnect ... FAILED

failures:

---- runtime::tasks::hub_tests::finish_operator_prompt_rejects_a_project_replaced_at_the_final_check stdout ----

thread 'runtime::tasks::hub_tests::finish_operator_prompt_rejects_a_project_replaced_at_the_final_check' (1065005) panicked at crates/server/src/runtime/tasks/hub_tests.rs:2249:23:
called `Result::unwrap_err()` on an `Ok` value: PromptFinished { workspace_id: Id(434b3c53-1361-48dd-91f5-0b7fb6c410d7), request_id: Id(c2d2187b-993f-45ff-a269-2603ceda83b1), run_id: PromptRunId([redacted]), instruction_id: Id(9898082f-26b7-458c-ac13-869885b0c84e) }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::tasks::hub_tests::finish_operator_prompt_requires_the_handoff_and_keeps_the_result_after_disconnect stdout ----

thread 'runtime::tasks::hub_tests::finish_operator_prompt_requires_the_handoff_and_keeps_the_result_after_disconnect' (1065006) panicked at crates/server/src/runtime/tasks/hub_tests.rs:2176:27:
called `Result::unwrap_err()` on an `Ok` value: Object {"instruction_id": String("a21888f4-6aa2-4656-8f89-28e9f068d540"), "request_id": String("f8f23b43-3bc7-4fcc-b14a-341947237c57"), "state": String("sent"), "task_file": String("task.md")}


failures:
    runtime::tasks::hub_tests::finish_operator_prompt_rejects_a_project_replaced_at_the_final_check
    runtime::tasks::hub_tests::finish_operator_prompt_requires_the_handoff_and_keeps_the_result_after_disconnect

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 772 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後の対象サーバー9件では、待機後に同じworkerで物理PJを観測し、現行アプリとActorを確認した。置換後の確定と既存結果の公開を拒否し、元の名前へ戻した後も旧結果を返さなかった。

## R2の配布用再検証

製品 `70bc9a7b25232f5066f8f0604ebf13dd76592e65` の対象Rust39件、Node SDK14件、実OpenSSHと通常ブリッジ各1件が成功した。物理PJの観測途中で置換した場合の確定・照会の拒否、両SDKの確定済みと未確定切断、結果の専用応答を要求側が読まずに切断した後の確定保持を再検証した。設定52入口の復元と外部worktreeの追跡対象に変更がないことを確認した。

[再検証ログ](external-machine-operator-completion-r2.log)と[集計](external-machine-operator-completion-r2.json)を保存した。

## R2の指摘の負対照

製品 `70bc9a7` に停止点と試験だけを加えた。物理PJを確認した後、現行アプリの権限取得に進む前にPJを置換した。旧コードは確定応答と旧履歴を返した。

```text
running 2 tests
test runtime::tasks::hub_tests::operator_prompt_finish_rejects_project_replacement_after_initial_proof ... FAILED
test runtime::tasks::hub_tests::operator_prompt_history_rejects_project_replacement_after_initial_proof ... FAILED

failures:

---- runtime::tasks::hub_tests::operator_prompt_finish_rejects_project_replacement_after_initial_proof stdout ----

thread 'runtime::tasks::hub_tests::operator_prompt_finish_rejects_project_replacement_after_initial_proof' (1116859) panicked at crates/server/src/runtime/tasks/hub_tests.rs:2265:27:
called `Result::unwrap_err()` on an `Ok` value: PromptFinished { workspace_id: Id(a5e4dd92-2da0-445f-bc33-dc4cdecc93fc), request_id: Id(34bd4f7e-7d75-41f1-8047-bd602389424f), run_id: PromptRunId([redacted]), instruction_id: Id(04b7e9ff-3b74-4c35-ae93-fbc57c19974b) }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::tasks::hub_tests::operator_prompt_history_rejects_project_replacement_after_initial_proof stdout ----

thread 'runtime::tasks::hub_tests::operator_prompt_history_rejects_project_replacement_after_initial_proof' (1116861) panicked at crates/server/src/runtime/tasks/hub_tests.rs:2262:27:
called `Result::unwrap_err()` on an `Ok` value: Object {"instruction_id": String("4696c7d9-63a2-45e5-b3ce-7e2fb71b7507"), "request_id": String("54951ec5-e8c8-4b51-a660-f8149786caa8"), "state": String("sent"), "task_file": String("task.md")}


failures:
    runtime::tasks::hub_tests::operator_prompt_finish_rejects_project_replacement_after_initial_proof
    runtime::tasks::hub_tests::operator_prompt_history_rejects_project_replacement_after_initial_proof

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 774 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後、同じ停止点を含む対象サーバー11件が通過した。新しい2件で確定と履歴の両経路が置換を拒否し、元のディレクトリを同じ名前へ戻しても古い履歴を返さなかった。

## R3の配布用再検証

製品 `e6069d81b83940f82e45dfa25e0185bdb4c9e411` の対象Rust41件、Node SDK14件、実OpenSSHと通常ブリッジ各1件が成功した。権限取得前の物理PJ置換を追加の2件で検証し、以前の負対照と双方のSDKを再検証した。隔離worktreeの追跡対象が変更されていないこと、smoke設定52入口の復元を確認した。

[再検証ログ](external-machine-operator-completion-r3.log)と[集計](external-machine-operator-completion-r3.json)を保存した。

## R3の指摘の負対照

旧方式で共有ロックを取得したまま物理確認を停止すると、別の操作から台帳を取得できず、照会も時間内に返らなかった。旧方式で論理名を正規化した直後にシンボリックリンクを付け替えると、既に開く予定だった旧パスを読み、置換を拒否しなかった。期待した失敗を [共有ロックのログ](negative-shared-guard.log) と [論理名のログ](negative-logical-project-name.log) に保存した。

修正後のサーバー13件と永続化68件が通過した。50msの照合待機を超えると共有ロックを手放し、別の照会で未確定を確認できる。元の照合が確定していない場合だけ、現在の対象で改めて確定できる。差し替えを確認した遅い照会では、元の名に戻しても古い履歴を返さなかった。通常のシンボリックリンクを使った元の履歴照会も成功した。

## R4の配布用再検証

製品 `40f75cc5826624ac12d916174c171e664a2f78f6` の対象Rust44件、Node SDK14件、実OpenSSHと通常ブリッジ各1件が成功した。共有ロックの期限切れと論理名の置換を追試し、隔離worktreeの追跡対象とsmoke設定52入口の復元を確認した。

[再検証ログ](external-machine-operator-completion-r4.log)と[集計](external-machine-operator-completion-r4.json)を保存した。
