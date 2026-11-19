# 検証記録 — 拡張から操作元への起動依頼

## 受け入れ基準

- AC1 合格。拡張NDJSONの厳密な現在の型、2種のCLI、対象と相対パスを検査した。同じアプリとパスの繰り返しでは同じIDを返した。別パスで重複する依頼を拒否し、Bでエンジンを起動しなかった。
- AC2 合格。現行アプリと実行世代、承認済みの起動権限、現在のワークスペースを確認した。指示ファイルを書き換えた後も受理時の本文を保持した。物理プロジェクトの差し替えと拡張の終了で失効し、別世代から参照できなかった。
- AC3 合格。実サーバーと実拡張から5件を登録し、通常ログインのHTTPでID順に4件と1件を取得した。同じログインの現行WebSocketからのみ拒否でき、無資格と別Cookieを拒否した。本文・絶対パス・引受能力を一覧と照会から取得できず、保存済みセッションのバイト列に変更がなかった。
- AC4 合格。既存タスクと準備枠、保有枠、実行世代の枠を共有する。取消、期限、物理プロジェクトの変更で受理した本文を回収する。記録は実行中のメモリに置き、拡張の実行世代とサーバーの終了処理で回収する。
- AC5 合格。実RustとNodeの拡張プロセスで、同じ受付IDの照会と通常利用者からの拒否を確認した。両SDKの型、対象・IDの相関、未提供メソッドの処理を確かめた。TypeScript型検査が成功した。

## 開発中の確認

タスク契約のRust4件、受付・HTTPの4件、SDKのRust10件・Node65件と実SDKプロセス2件に成功した。TypeScriptの型検査も成功した。

## 失敗の証跡

隔離した配布用の初回で、公開する操作の件数を従来の5件に固定していた既存試験が失敗した。実行したコマンドは ./scripts/aidev smoke 20261119-native-extension-operator-requests。以下は失敗の出力。[初回の実出力](external-extension-operator-requests-r1.log) [検証情報](external-extension-operator-requests-r1.json)

```text
---- runtime::tasks::hub_tests::feature_admission_uses_actual_authority_not_copied_allow_and_closes_with_provider stdout ----

thread 'runtime::tasks::hub_tests::feature_admission_uses_actual_authority_not_copied_allow_and_closes_with_provider' (3413999) panicked at crates/server/src/runtime/tasks/hub_tests.rs:973:9:
assertion `left == right` failed
  left: 8
 right: 5


failures:
    runtime::tasks::hub_tests::feature_admission_uses_actual_authority_not_copied_allow_and_closes_with_provider

test result: FAILED. 735 passed; 1 failed; 2 ignored; 0 measured; 0 filtered out; finished in 133.57s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
smoke: fail (exit 101)
```

開発中の初回Node検証はネイティブコーデックへの環境変数を設定していなかった。ビルドしたコーデックの絶対パスを渡し、再実行した全65件が成功した。

負対照は製品 9ea70d2 の別worktreeで実行した。一致する依頼の再利用、物理PJの差し替え検出、共有する実行世代枠を外すと、それぞれ対応する試験が失敗した。再利用の試験では、書き換え後の同じファイルに対する2度目の要求が成功せず、tests.rs:834 の成功を期待する箇所で止まった。負対照の集計スクリプトは、エラーのコード名がDebug出力に現れると見込んで最初の集計に失敗した。実出力の試験名・行番号・エラーの発生と他の2件を確認し、worktreeを元の製品に戻したことを確かめた。[実出力](negative-extension-operator-requests.log) [検証情報](negative-extension-operator-requests.json)

## 起動確認

権限試験を修正した対象1件が成功した。隔離worktreeの配布用 `4b36984` と専用HOMEで、Rust794件とNode65件の計859件、TypeScript型検査が成功した。Rust794件に、最初のサーバー群では除外し必要な実行ファイルを揃えてから実行した実Rust・Node SDK 2件を含む。試験は実サーバーと通常HTTP・WebSocketを開始した。隔離worktreeに追跡差分がなく、恒久のsmoke設定49件は同じバイト列へ戻った。[実出力](external-extension-operator-requests.log) [検証情報](external-extension-operator-requests.json)

```text
smoke: 20261119-native-extension-operator-requests
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --extension-operator-requests
smoke: pass (exit 0)
```

## 未検証の範囲

Aでの引き受けと固定CLIの起動、SSHでの接続、VueとCLIの引き受け操作、追加指示は上位計画T7の後続に残る。今回はLinuxの実拡張とBの通常利用者APIを検証した。

## 最終レビューの修正

T7では、Source公開中の受付を終端にする、UUIDの両順で同じ依頼を返す、通常HTTPが物理ディレクトリの変更を観測した後に元へ戻しても依頼を復活させない、の3件を追加した。既存試験と合わせて対象の6件が成功した。修正前の製品に試験だけを足すと意図した3件が失敗した。非Linux向けでは通常HTTPの専用関数を呼ぶ入口と同じ条件でビルド対象を絞った。[負対照の実出力](negative-extension-operator-review-r1.log) [検証情報](negative-extension-operator-review-r1.json)

T8では別の2枠でプロジェクトを読む。実workerを2件保持し、最初の依頼元を切断した後も3件目を拒否する。通常ログインの状態保存は成功し、タスク終了が残ったworkerを待つ。対象7件が成功した。修正前は同じ条件で実ログインが Err(Persistence) になった。[負対照の実出力](negative-extension-operator-storage.log) [検証情報](negative-extension-operator-storage.json)

T7・T8を含む製品 d6d8013 を隔離し、配布用と専用HOMEで再実行した。Rust797件とNode65件の合計862件、TypeScript型検査、実Rust・Node拡張の受け渡しが成功した。実SDK2件はRust797件に含む。恒久のsmoke設定49件をバイト列まで戻し、隔離worktreeに追跡差分がないことを確認した。[実出力](external-extension-operator-requests-r3.log) [検証情報](external-extension-operator-requests-r3.json)

```text
smoke: 20261119-native-extension-operator-requests
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --extension-operator-requests
smoke: pass (exit 0)
```

T9では、同じパスを通常ファイルやループするリンクに置き換え、元へ戻しても依頼を復活させないことを確認した。また実workerを止めたまま、読取りの期限を進めてTimeoutを受け、停止が引き続きworkerを待つことを確認した。プロジェクトファイルのRust42件と対象のサーバー9件が成功した。修正前には、通常ファイル置換のあとPendingが復活し、期限後の応答はworkerを待ち続けていた。[負対照の実出力](negative-extension-operator-review-r2.log) [検証情報](negative-extension-operator-review-r2.json)

T9を含む製品 26b23f5 の隔離した配布用を専用HOMEで検証した。Rust800件、Node65件、合計865件が通過した。実SDKの2件はRustの集計に含む。TypeScript型検査と、恒久のsmoke設定49件の復元も成功した。[実出力](external-extension-operator-requests-r4.log) [検証情報](external-extension-operator-requests-r4.json)

```text
smoke: 20261119-native-extension-operator-requests
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --extension-operator-requests
smoke: pass (exit 0)
```

T10ではLinuxの非特権UIDで権限000のディレクトリ置換と復元、別の有効なPJへ差し替えた直後の新規登録、現行スコープでの競合、照合枠を埋めたときのtask_unavailableを確認した。修正前の作業ツリーに試験だけを追加すると復元、新規登録、照合枠の3件が意図した理由で失敗した。最終差分ではタスク関連49件と実拡張のHTTP試験1件が通過した。負対照の記録は行末の空白のみを取り除いた。[負対照の実出力](negative-extension-operator-review-r3.log)

## T10の正式試験の初回

製品d8f0cb3の配布用の初回は、従来のIO停止待ち試験が実workerへ入る前に停止を要求できる競合で失敗した。初回のコマンドは ./scripts/aidev smoke 20261119-native-extension-operator-requests。同じライブラリは直前の配布用試験で27件成功し、両コミット間にcrates/tasksの製品差分はない。実workerが試験のブロックに入った時点を観測してから停止するよう試験を直す。[初回ログ](external-extension-operator-requests-r5.log) [検証情報](external-extension-operator-requests-r5.json)

```text
---- io::tests::cancelled_shutdown_waiter_keeps_join_for_next_waiter stdout ----

thread 'io::tests::cancelled_shutdown_waiter_keeps_join_for_next_waiter' (3698152) panicked at crates/tasks/src/io/tests.rs:158:25:
called `Result::unwrap_err()` on an `Ok` value: Ok(())


failures:
    io::tests::cancelled_shutdown_waiter_keeps_join_for_next_waiter

test result: FAILED. 26 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.01s

error: test failed, to rerun pass `-p sodashitsu-tasks --lib`
smoke: fail (exit 101)
```

T11の変更後は、2件の停止試験が実workerのブロック開始まで待つ。IOの全27件がローカルで通過した。製品の停止処理は従来の経路を使う。

T10・T11を含む製品 097a968 の隔離配布用で、Rust801件、Node65件の計866件、TypeScript型検査が通過した。実SDKの2件はRustに含む。恒久設定49件の復元と追跡差分なしを確認した。集計補助は、既存試験を拡張したケースを新規の独立試験に数えて802件を見込んでいた。正式smokeは終了0であり、実出力の7群が27、12、0、10、743、7、2件であることを照合した。[実出力](external-extension-operator-requests-r6.log) [検証情報](external-extension-operator-requests-r6.json)

```text
smoke: 20261119-native-extension-operator-requests
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --extension-operator-requests
smoke: pass (exit 0)
```

T12では、実IOが置換を検出した後に設定を公開中の状態へ置き、元のディレクトリへ戻しても旧依頼が復活しないことを確認した。旧ワークスペース設定で始めた一覧リクエストの途中で新設定を公開し、新PJの真正な依頼を作った場合に、新しい依頼と本文が保持されることを確認した。修正前の2件が意図した理由で失敗した。修正後のタスク実行系51件と、実Python・Rust・Node拡張を含む対象14件が通過した。[公開競合の負対照](negative-extension-operator-review-r4-status.log) [旧一覧の負対照](negative-extension-operator-review-r4-list.log)

T12を含む製品 05e1442 の隔離配布用で、Rust803件、Node65件の計868件と型検査が通過した。実SDKの2件をRustに含む。恒久設定50件を元のバイト列に戻し、隔離worktreeの追跡差分なしを確認した。[実出力](external-extension-operator-requests-r7.log) [検証情報](external-extension-operator-requests-r7.json)

```text
smoke: 20261119-native-extension-operator-requests
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --extension-operator-requests
smoke: pass (exit 0)
```
