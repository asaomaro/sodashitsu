# 独立点検 · サーバー内のWebプレビューヘルパー管理接続

## 要件

- R1 should。今回の入口は試験から使うサーバー内の接続に限定することを明記した。
- R1 should。新規プロセス・PTY・認証ファイル・管理待受の観測範囲と、予定する転送待受1件を記した。
- R1 should。現行・失効済みの表示IDの入力元と、受付前・公開前・書込み応答喪失を区別し、通知・上流書込みの数を合わせた。
- R1 should。実SSEとWSを開いたまま各停止を再現し、待受・上流・実行をどこから観測するかと、個別閉鎖で維持する他の表示・端末を記した。

要件R2の残指摘は0件。

## 設計

- R1 should。`start_by` は初回送出のみ、公開は `reply_by` と受付から4秒を上限とした。
- R1 should。結果を引き渡す順序を公開点で固定し、その前に失効した結果とゲートを処分する条件を記した。
- R1 should。runtimeの停止で新規を拒否する時点、論理権限を失効する時点、枠を返す条件を記した。
- R1 should。受付の等号、公開直前の失効、送信後の応答喪失で観測する件数と結果を記した。

- R2 should。初回Ready通知の確定自体も元接続とrunのガードの内側で行うと記した。

## 構造設計

- R1 should。管理切断・ログアウトとiframeから到達する実上流の経路を図に加えた。
- R1 should。元WS、専用IDによるプレビュー権限、物理回収まで保持する登録枠を区別した。
- R1 should。AC1・AC3の試験を止める役、前後を比較する対象、各物理経路の観測元を記した。

構造設計R2の残指摘は0件。

## タスク

- R1 should。元WSの切断と表示許可の取消を別々の入力にし、照合前・照合後の失効を記した。
- R1 should。共用処理を単独で呼ぶ試験の実リースと、実入口で再確認する範囲を記した。
- R1 should。停止時の新規登録拒否と、物理閉鎖の前後で枠が保持・返却されることを記した。
- R1 should。外部worktreeの起動コマンドと、予定する転送用待受と管理待受の差を記した。

タスクR2の残指摘は0件。

## タスク点検ログ

### T1

- R1 should。現行表示の期限を所有元・runの公開ガードの内側でも確認し、ガードを待つ間に期限へ達した表示には能力を発行しない。[conv:-]

T1 R2の残指摘は0件。通常の6件に加え、修正後のサーバープレビュー70件が通った。別WS・別ログインの専用接続、許可取消、元WSの閉鎖、旧runのUUIDを試験した。

### T2

- R1 should。上流を取り消した後の成功応答にも、初回割当てまたは更新で取得した現行の表示・run・ヘルパーの公開ガードを掛けた。個別の表示が閉じた場合の確定した失効は別に扱い、他の現行表示の接続を維持できる。[conv:regression-negative-control]

取消返信の負対照では、実アプリWSの取消後に返信だけを保留し、元のrunを停止した。取消返信を現行の割当てで検査する箇所だけを外すと、失効済みrunの成功を返した。試験後は元の実装へ復元し `cmp` で一致を確認した。

```text
running 1 test
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_does_not_publish_a_cancel_receipt_for_an_ended_run ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_does_not_publish_a_cancel_receipt_for_an_ended_run stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_does_not_publish_a_cancel_receipt_for_an_ended_run' (732338) panicked at crates/server/src/runtime/panes/tests/preview_managed_local.rs:336:5:
assertion `left == right` failed
  left: Ok(Some(Object {"removed": Bool(true)}))
 right: Err(Transport)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_does_not_publish_a_cancel_receipt_for_an_ended_run

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1090 filtered out; finished in 0.26s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

T2 R2の残指摘は0件。復元したプレビュー試験75件と、内部接続の焦点試験6件が通った。実上流の書込みの受信1件、旧runの取消返信なし、開始前期限・途中取消と独立した応答期限を観測した。
