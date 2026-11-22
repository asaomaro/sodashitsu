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

### T3

- R1 should。通知IDが失効したときの実際の `notification_not_found` を対象変更として表示する。
- R1 should。送信待ちの通知に対応済みが届いたら、その以前の判断をWSに送らない。

R2の残指摘は0件。Vue型検査と単体104件が通過。二つの初回値の順、A→B→Aの旧watch、同一runのID、遅延返信と新しい全体snapshotの順序、切断後の旧操作の送信なしを検証した。Linux以外の通常WSでも通知メソッドは解析され、未対応応答で通常接続を維持する。この環境はLinuxのみのため他のターゲットの実行は後続。

次は個別の修正だけを外した負対照と、復元後の合格。復元ファイルとの一致は `cmp` で確認した。

#### code

```text

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/notifications.test.ts (10 tests | 1 failed | 9 skipped) 11ms
   ❯ notification screen (8)
     × reports notification_not_found while the old row is still present 9ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/notifications.test.ts > notification screen > reports notification_not_found while the old row is still present
AssertionError: expected { phase: 'ready', …(4) } to match object { waiting: [ { …(5) } ], …(3) }
(1 matching property omitted from actual)

- Expected
+ Received

@@ -1,8 +1,8 @@
  {
    "deferred": [],
-   "feedback": "changed",
+   "feedback": "failed",
    "pending": null,
    "waiting": [
      {
        "kind": "waiting",
        "notice_id": "00000000-0000-0000-0000-00000000000c",

 ❯ tests/notifications.test.ts:169:22
    167|     h.updates[0]!.reject(Object.assign(new Error('changed'), { code })…
    168|     await action;
    169|     expect(h.view()).toMatchObject({ waiting: [row], deferred: [], pen…
       |                      ^
    170|   });
    171|

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed (1)
      Tests  1 failed | 9 skipped (10)
   Start at  10:45:22
   Duration  208ms (transform 77%, import 12%, tests 9%, worker 2%)

```

#### pace

```text

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/notifications.test.ts (10 tests | 1 failed | 9 skipped) 8ms
   ❯ notification screen (8)
     × prevents a paced update from being sent after the notice is resolved elsewhere 7ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/notifications.test.ts > notification screen > prevents a paced update from being sent after the notice is resolved elsewhere
AssertionError: expected [ { …(5) } ] to deeply equal []

- Expected
+ Received

- []
+ [
+   {
+     "notice_id": "00000000-0000-0000-0000-00000000000c",
+     "pane_id": "00000000-0000-0000-0000-00000000000a",
+     "run_id": "00000000-0000-0000-0000-00000000000b",
+     "status": "deferred",
+     "workspace_id": "00000000-0000-0000-0000-000000000001",
+   },
+ ]

 ❯ tests/notifications.test.ts:196:21
    194|     dispatch.resolve();
    195|     await action;
    196|     expect(packets).toEqual([]);
       |                     ^
    197|     expect(view).toMatchObject({ waiting: [], deferred: [], pending: n…
    198|   });

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed (1)
      Tests  1 failed | 9 skipped (10)
   Start at  10:45:23
   Duration  246ms (transform 72%, import 16%, tests 9%, worker 3%)

```

### T4

- 実OpenSSHのChromium試験で、接続先の既存通知メソッドの拒否と、通知返信が中継IOの認証ロックを再取得する問題を検出した。TerminalClientのロールと接続先の同じセッションを照合し、実送出の保護を既存の中継writerへ渡した。通知判断の対象取得にも同じ資格を適用した。
- 通常・再起動・実OpenSSH・run交代・ワークスペースの再選択・再認証を含むChromiumの5件が通過した。実OpenSSHでは切替先の実フレームに対応済みの保存を確認し、元の別画面の通知に影響しないことを確認した。ログは `/tmp/soda-native-notification-vue-t4-all.log`。退行の原ログは `/tmp/soda-native-notification-vue-t4-machine-after-allowlist.log`（初回の切替先未表示）と `/tmp/soda-native-notification-vue-t4-machine-decision.log`（切替先判断の失敗）。

## 最終独立レビュー R1

確定 `ea01aefe` の配布版で二つの退行を再現した。被覆AC3件、gap 0。

- [must] 購読中のワークスペースの最後のペインを別ログインで閉じると、管理WSがEOFになる。確立後は同じ現行の版の空の通知一覧を送れるようにする。 [conv:-]
- [must] 切替前の通知応答の5秒期限で、切替先を表示中の管理WSも閉じる。古い選択の待機と遅延返信の識別を現在の接続から切り離す。 [conv:-]
- [should] 対象ペイン・runまでの操作フレーム照合、同じ現行通知の認証済み再接続、保存済み返信保留中の通信切断を実ブラウザーで確認する。 [conv:-]

R1差し戻し後、購読確立済みのワークスペースの削除を空の一覧として同じ接続に反映する。切替済み要求の期限で現在の接続を更新せず、遅れた返信を受信しても適用しない。実Chromiumで旧購読の期限切れと現行Bの継続、決定対象4 ID、保存済み返信の中断から認証済み再接続までを確認した。横断点検R2の残指摘は0件。変更したブラウザー試験を候補 `ea01aefe` の配布版でも実行し、旧接続が1件閉じることを確認した（原ログ `/tmp/soda-native-notification-vue-review-timeout-negative-exact.log`）。変更後は実Chromium6件、Vue単体105件、Rust通知14件が成功した。

## 最終独立レビュー R2

AC1〜3の機能修正とリリース版の136試験が通過した。追加で回帰の負対照を要求された。

- [should] ワークスペース削除の回帰試験自体を対象変更なしで失敗させ、その生出力を記録する。 [conv:regression-negative-control!]

## 最終独立レビュー R3

旧判定へ戻すと同じワークスペース削除試験は管理WSのリセットで失敗し、復元した実装で成功した。差分を確認し、配布検証済みの `709cdaf2` の通知実装を維持した。最終再レビューの残指摘は0件。
