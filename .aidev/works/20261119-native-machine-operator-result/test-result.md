# 検証記録 — 操作元の担当起動結果

## 開発中の確認

Rustの型とSDK104件、Node SDK13件、SDKのTypeScript型検査、サーバーの静的検査が通過した。Bの構造・状態の対象4件、実A/Bの起動7件が通過した。

実OpenSSHの開発ビルドで、2種類のSDKが別プロセスとして動き、元の依頼を照会して成功を取得した。CLI不在について、Rust SDKは `engine_unavailable` を取得した。Aの現在の実行先、Bの通知の回数と照会、通常の一覧、子の停止と通常シェルの復元を確認した。

## 失敗の証跡

開発中の最初のサーバーテストでは、テスト専用の応答制御に `Mutex` のパスがなくコンパイルで停止した。型のパスを修正し、実A/Bの起動7件が通過した。

```text
error[E0425]: cannot find type `Mutex` in this scope
  --> crates/server/src/runtime/tasks/operator.rs:93:15
   |
93 |     response: Mutex<Option<PausedResultResponse>>,
   |               ^^^^^ not found in this scope
error[E0433]: cannot find type `Mutex` in this scope
  --> crates/server/src/runtime/tasks/operator.rs:248:23
   |
248 |             response: Mutex::new(Some(PausedResultResponse { committed, release })),
    |                       ^^^^^ use of undeclared type `Mutex`
```

## 配布用ビルドの受け入れ試験

製品 `0f40a44fed2f13d266457cb19167ca55ed46c8ec` から、作業フォルダ外の独立 worktree、専用 target、隔離 HOME で `./scripts/aidev smoke` の `--machine-operator` を実行した。Rustは871件成功、2件は既定で除外。Node SDKは13件成功。担当起動、通常のブリッジ、通常SSHの実プロセスシナリオ各1件が成功した。設定の52入口をバイト単位で復元し、外部worktreeの追跡対象に変更はなかった。

|受け入れ基準|結果|
|---|---|
|AC1|専用通信で同じ物理Actor、引受値、PJを照合した。別Actor、閲覧権限、誤った引受値、二回目の結果、PJ置換後の照会を各々拒否した。|
|AC2|同じ通常ログインと物理接続で一回通知した。Aの画面を閉じても報告を確認でき、Bが結果を確定した後で返信を落としてもAの結果を保持し、再接続時に再送しなかった。|
|AC3|Bの元の依頼から成功、固定の失敗理由、不明の状態を扱う。別の対象を検出し、引受値とAの実行先をSDKや通常の公開一覧に含めない。|
|AC4|実OpenSSHで実Rust・Node SDKが `launched` を照会。Rust SDKがCLI不在時の `engine_unavailable` を照会。64 KiBの初期指示、実PTY二件、通常シェルの復元二件を確認した。|

[出力ログ](external-machine-operator.log)と[集計・環境](external-machine-operator.json)を保存した。モデルの応答や作業完了の判定は検証範囲外。

## R1で見つかった起動先消失の負対照

旧実装に回帰観測だけを加えた試験は、Actor失効後の内部起動先が `None` になって失敗した。修正後のB側対象4件では、同じ切断後も起動先が保持され、物理PJの置換後に内部記録が破棄された。

```text
running 1 test
test runtime::tasks::hub_tests::machine_operator_finishes_once_and_keeps_the_result_only_for_the_current_project ... FAILED

failures:

---- runtime::tasks::hub_tests::machine_operator_finishes_once_and_keeps_the_result_only_for_the_current_project stdout ----

thread 'runtime::tasks::hub_tests::machine_operator_finishes_once_and_keeps_the_result_only_for_the_current_project' (610124) panicked at crates/server/src/runtime/tasks/hub_tests.rs:1019:5:
assertion `left == right` failed
  left: None
 right: Some(Launched(Location { workspace: Id(559f424e-5ed1-45bc-a10c-acddfe13c481), tab: Id(bb306cd3-7bc9-4659-b5ea-196b28deeb9f), pane: Id(814f2847-380d-4e47-9f8f-524de9844f19), run: Id(76b5fe4a-0d7f-47d8-a81c-2d76b0fbacdf) }))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::tasks::hub_tests::machine_operator_finishes_once_and_keeps_the_result_only_for_the_current_project

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 764 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## R2の配布用再検証

製品 `a51ae6720871d506364a1363f4a3e4ae118a508a` の隔離配布用で、専用通信8件、Bの領域4件、Aの起動7件、Rust SDK10件（Rust計29件）、Node SDK13件、実OpenSSHシナリオ1件が成功した。設定52入口をバイト単位で復元し、外部worktreeの追跡対象に変更はなかった。

両SDKでそれぞれ起動成功と `engine_unavailable` を取得した。相手の拡張から取得した成功済みの実UUIDを指定し、双方で `task_not_found` を確認した。同じ実OpenSSHの専用経路で別Actorの `Finish` が404、元Actorの一回目は200、二回目は409、同じrealmを再開した別の物理接続は404であった。

[再検証ログ](external-machine-operator-r2.log)と[集計・環境](external-machine-operator-r2.json)を保存した。R1の通常SSHと通常ブリッジはR1の隔離配布試験ですでに確認しており、R2は変更に関係する対象を再実行した。
