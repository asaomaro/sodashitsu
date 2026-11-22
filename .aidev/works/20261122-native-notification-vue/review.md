# 独立点検 · VueでClaude Codeの通知の判断を共有する

## 要件

- R1 should。実PTYの既存hook入力と実Chromiumの判断通知IDの照合を記した。
- R1 should。古い先送り返信を保留する順序と同一runの新しい待機の区別を記した。
- R1 should。再起動前と再起動後で共有状態の同じ通知IDと判断を照合する。
- R1 should。切替先の購読成立をDOMから確認する時点と切断時の操作解除を記した。

R2の残指摘は0件。

## 設計

- R1 must。購読と更新の型を定義し、接続世代と選択ごとのwatch_idを照合する。
- R1 should。現在通知と共有判断の初回の両方を揃えてから表示と操作を開始する。
- R1 should。実hook入力の順、認証喪失とrun終了の保留区間、エラー表示の観測を記した。
- R1 should。別機器への切替と同一WSのA→B→Aを検証する。

- R2 should。認証喪失とrun交代の失敗表示を個別にDOMで観測する条件を追記した。

## 構造設計

- R1 should。判断受付とUUID・runの照合、保存の順序を図に分けた。
- R1 should。接続先WSの待機とwatchの照合、操作元Aの現在機器と物理接続の転送確認を記した。
- R1 should。各ACの通知ID、revision、watch、切断時のDOMと再送を何で観測するかを対応させた。

## タスク

- R1 should。入力・両出力ごとに異なるID、nil、重複、零revisionの拒否を確認する。
- R1 should。送出候補の手前を止めて同じWSのA→B→Aと別WS継続を確認する。実入力後は同じrunの通知IDを比較する。
- R1 should。初回値の両順序と切断・切替後の旧送信0件をクライアント試験に割り当てた。
- R1 should。再起動後の元通知IDと対応済み、実機器切替時の新watchのDOMと旧返信の順を明記した。

- R2 should。正規整数から生成する試験をT1、Vueの両受信で非正規表記を拒否する試験をT3に割り当てた。

## タスク点検ログ

### T1

独立点検R1の残指摘は0件。既存の判断状態の試験を含めて通知プロトコル10件が通過した。正規UUID、重複・nilと境界の64/65件、初回と更新の実JSONを確認した。

### T2

- R1 must。追跡付きプロンプトが実PTYに送られて同じ待機を閉じる処理から、現在一覧の更新も通知する。物理公開時に元のrunと各待機も照合した。
- R1 should。待機変更と送出世代を同じワークスペースに限定した。購読の終了で元の作業を失効させ、元のワークスペースの結果が表示に戻らない。

R2の残指摘は0件。実WebSocketの8件と、実PTYの追跡付き送信1件が通った。源の待機から新UUIDを同じrunで観測し、保留中のA→B→A・別ログインのログアウトと継続、通常の全更新を確認した。追跡付き送信後は同じ購読に空の更新が届き、保留した旧候補を解放した別WSにも旧待機を送らなかった。既存の機器bridgeには送出の保護と端末用actorの現行資格を使う。配布Vueと機器切替はT4で実行する。

物理書込み後に待機の変更を通知する一行だけを外して再ビルドしたところ、同じ実WSを待つ試験は失敗した。ファイルを戻したことを `cmp` で確認し、再ビルドして同じ結合試験を通した。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: field `changes` is never read
  --> crates/server/src/runtime/panes/notifications.rs:30:5
   |
26 | struct Waiting {
   |        ------- field in this struct
...
30 |     changes: WorkspaceChanges,
   |     ^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1m 27s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/7850ff79d691a5e2/out/sodashitsu_server-7850ff79d691a5e2)

running 1 test
test runtime::machines::scope::tests::machine_launch::actual_prompt_pane_accepts_only_the_current_waiting_observation ... FAILED

failures:

---- runtime::machines::scope::tests::machine_launch::actual_prompt_pane_accepts_only_the_current_waiting_observation stdout ----

thread 'runtime::machines::scope::tests::machine_launch::actual_prompt_pane_accepts_only_the_current_waiting_observation' (980739) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:1388:6:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::machines::scope::tests::machine_launch::actual_prompt_pane_accepts_only_the_current_waiting_observation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1103 filtered out; finished in 6.09s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```
