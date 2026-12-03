# テスト結果: 端末別リマインダー

全3タスク・全体cross・正式testが通過した記録。独立最終レビューとstrict検査・着地はこれからで、移行進捗率への受け入れ計上はまだ行っていない。以下の初期・追補の節は、その時点の失敗と修正の履歴を残す。

## 実行したもの

- 共有protocol: `cargo test --release --locked -p sodashitsu-protocol --features json desktop_reminders` — 1 passed。[生出力](evidence/t1-protocol-v1.log)
- server: `cargo test --release --locked -p sodashitsu-server --features test-support --lib reminders` — 8 passed、0 failed、0 ignored。[生出力](evidence/t1-server-v3.log)
- 同じ確定したserver test binaryの `schedules --test-threads=2` — 23 passed。一般予約の認証・保存・実PTY・停止・bridgeなどを再ビルドせず検証した。[生出力](evidence/t1-legacy-schedules-v3.log)
- `cargo fmt -- --check`・Python AST・通常の `cargo build --release --locked -p sodashitsu-server --bin soda` — exit 0。[整形](evidence/t1-fmt-v3.log) [構文](evidence/t1-python-v3.log) [配布用build](evidence/t1-build-normal-v3.log)
- 通常release binaryの隔離実API smoke — 認証、別端末の対象一致、期限前削除、到着後の予約削除と確認、停止中の期日・再起動、一般コマンド予約の共存、壊れた専用保存の局所障害が通った。独立したstateで、エスケープの多い本文がバイト枠に達した際の413、既存内容の保持、再起動後の読戻しも通った。[生出力](evidence/t1-live-runtime-v3.log)

Rustの一意な検証ケースは計32（1+8+23）。補助診断で実行した状態処理5件は同じ同期テストを取り出したものなので重複計上しない。NCの再実行も新しいケース数に加えない。

## 受け入れ基準ごとの判定

- AC1〜AC6: サーバーとT2/T3の実GTK経路をタスク単位で検証済み。work全体の正式判定は外部worktreeのsmokeと独立最終レビュー後に行う。
- AC7・AC-I1〜AC-I5: T3の実CORE/PCM・プロセス所有とGTK全経路のタスク検証を完了。正式判定はtest工程で行う。

## 失敗の証跡

初回serverは2 passed / 3 failed。[原出力](evidence/t1-server-v1.log)

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --features test-support --lib reminders
failures:

---- runtime::reminders::tests::due_delete_ack_and_recovery_keep_one_durable_arrival stdout ----

thread 'runtime::reminders::tests::due_delete_ack_and_recovery_keep_one_durable_arrival' (1585556) panicked at crates/server/src/runtime/reminders.rs:448:81:
called `Result::unwrap()` on an `Err` value: InvalidState
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::http::reminders::tests::save_failure_is_local_and_unknown_is_distinguished_from_rejection stdout ----

thread 'runtime::http::reminders::tests::save_failure_is_local_and_unknown_is_distinguished_from_rejection' (1585553) panicked at crates/server/src/runtime/http/reminders.rs:341:10:
called `Result::unwrap()` on an `Err` value: Elapsed(())

---- runtime::reminders::tests::accepted_save_survives_caller_drop_and_queued_revoked_caller_is_rejected stdout ----

thread 'runtime::reminders::tests::accepted_save_survives_caller_drop_and_queued_revoked_caller_is_rejected' (1585554) panicked at crates/server/src/runtime/reminders.rs:527:14:
called `Result::unwrap()` on an `Err` value: reqwest::Error { kind: Request, url: "http://127.0.0.1:44523/api/v1/logout", source: TimedOut }


failures:
    runtime::http::reminders::tests::save_failure_is_local_and_unknown_is_distinguished_from_rejection
    runtime::reminders::tests::accepted_save_survives_caller_drop_and_queued_revoked_caller_is_rejected
    runtime::reminders::tests::due_delete_ack_and_recovery_keep_one_durable_arrival

test result: FAILED. 2 passed; 3 failed; 0 ignored; 0 measured; 1481 filtered out; finished in 6.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

次のserverも3 passed / 3 failedで、推定したdeserialize修正では直らなかった。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --features test-support --lib reminders
failures:

---- runtime::reminders::tests::due_delete_ack_and_recovery_keep_one_durable_arrival stdout ----

thread 'runtime::reminders::tests::due_delete_ack_and_recovery_keep_one_durable_arrival' (1592737) panicked at crates/server/src/runtime/reminders.rs:506:81:
called `Result::unwrap()` on an `Err` value: InvalidState
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::reminders::tests::same_deadline_delivers_all_due_in_one_revision_and_order stdout ----

thread 'runtime::reminders::tests::same_deadline_delivers_all_due_in_one_revision_and_order' (1592738) panicked at crates/server/src/runtime/reminders.rs:583:82:
called `Result::unwrap()` on an `Err` value: InvalidState

---- runtime::http::reminders::tests::save_failure_is_local_and_unknown_is_distinguished_from_rejection stdout ----

thread 'runtime::http::reminders::tests::save_failure_is_local_and_unknown_is_distinguished_from_rejection' (1592734) panicked at crates/server/src/runtime/http/reminders.rs:341:10:
called `Result::unwrap()` on an `Err` value: Elapsed(())


failures:
    runtime::http::reminders::tests::save_failure_is_local_and_unknown_is_distinguished_from_rejection
    runtime::reminders::tests::due_delete_ack_and_recovery_keep_one_durable_arrival
    runtime::reminders::tests::same_deadline_delivers_all_due_in_one_revision_and_order

test result: FAILED. 3 passed; 3 failed; 0 ignored; 0 measured; 1481 filtered out; finished in 4.09s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

[原出力](evidence/t1-server-v2.log)。共有JSONパーサーの8MiB上限に対して16MiBを渡す設定不一致をfresh debugとroot直読で特定した。同依存の小さなrelease probeは16MiBでInvalidLimits、8MiBで成功し、原型flattenのroundtripも通った。不要なdeserialize追加を撤去し、8MiBと全pendingの将来到着分のバイト枠予約に修正した。[probe](evidence/parse-probe-cargo-v1.log)。保存ロックを保持したまま同じロックが必要なlogoutの完了を待つ試験は、実ResetToken受付による同期失効→保存解放→reset完了待ちの順へ修正した。

## 回帰の負対照

- 保存復元: 固定した修正前test binaryの既存recovery caseはInvalidStateで失敗し、同じ修正済みbinaryの同一caseは通った。テスト本文とhelpersのbytesは修正前後で一致している。[負例](evidence/t1-parse-control-negative-v3.log) [正例](evidence/t1-parse-control-positive-v3.log)
- 同一期日: 固定した修正前の通常配布用binaryでは、期日から2,209ms後に6件中3件となり、期待する6件のassertionが失敗した。同じ試験コードの修正済みbinaryは6件を確認できた。正例→負例→同じ正例への復帰を実行した。[初回正例](evidence/t1-batch-control-initial-positive-v3.log) [負例](evidence/t1-batch-control-negative-v3.log) [復帰正例](evidence/t1-batch-control-positive-v3.log) [試験コード](evidence/batch-control-source.txt)
- source1760件の最終freeze、成果物・試験コードのhashとmodeを照合し、作業ソースには変異を当てていない。[整合確認](evidence/t1-control-integrity-v3.json) [test binary](evidence/server-tests-receipt.json) [通常binary](evidence/soda-receipt.json)。実APIは同じ試験コード・相対期日・観測幅で、隔離したUUID・ログイン・現在時刻をrunごとに生成している。
- 修正前の成果物は同じ現在形式のT1実装であり、旧Node版や環境準備の失敗を対照に使っていない。保存復元のcaseでは同じ入力生成とSerdeの保存形式、同一期日では空の隔離stateと6件の小さい本文を使用するため、後者で16MiBの既存保存読戻し問題やバイト枠へは到達しない。

## 起動確認（smoke）

T1の通常binaryから実サーバーを起動した結果:

```text
ok isolated authenticated reminders, restart, device separation, schedules and corrupt state
ok escaped reminder byte budget, rejection and restart
```

committed外部worktreeで行う正式な `aidev smoke` は、T3を含むwork全体の実装後に実施する。

## 未検証の穴（skip / 環境不足）

- 保存後の結果不明は、実置換後の結果をtest hookで失う制御試験。物理ファイルシステムに不明な結果を起こしたという証拠にはしない。
- 容量内の全受理予約の到着と保存復元はRustの実モデルで検証した。実APIの大量エスケープ試験は、413・不変・再起動までを観測した。
- T1のtaskcheck R1/R2は各0件。上限後に確定した設定修正とバイト枠の規則は、rootの実行検証に加えて後続cross・独立最終レビューの対象とする。追加のtaskcheckラウンドは設けない。
- 本workの完了対象はLinux。GTK/音声のタスク検証は完了し、正式smoke・cross・最終レビューが残る。

## T2初期実装の診断（タスク未完了）

- releaseの管理クライアント7件、デスクトップ31 lib + 1 binが通過した。[クライアント](evidence/t2-initial-client-v1.log) [デスクトップ](evidence/t2-initial-desktop-v1.log)。T1とは別の39ケースだが、T2完成後に同じケースを再実行しても重複計上しない。
- 通常native-ui配布用buildが通過した。[生出力](evidence/t2-initial-build-v1.log)。サーバーは確定済みのT1通常binaryを再利用し、変更のないserverを再ビルドしていない。
- 隔離した実GTKで、日時入力・作成・実到着・Text interfaceから本文の完全一致・明示確認・別設定ディレクトリの非表示を確認した。[生出力](evidence/t2-initial-gtk-body-v4.log)。初期通常binaryはSHA256 `78259afc83ae9221b3ea11a092f51ddc91df2f4db4f78ed3ad9ab740a701dcaa`、8,631,392 bytes、mode 0755。異常系・キーボード・フォーカス等の受け入れはまだ完了していない。
- 初回GUIは隔離HOMEでparamikoを見つけられない準備エラー。[原出力](evidence/t2-initial-gtk-v1.log)。試験用Pythonの既存site-packagesを明示して解消した。次は共通AT-SPIヘルパーが同名のボタンを窓として選んでいた。[原出力](evidence/t2-initial-gtk-env-v2.log)。トップレベルのroleを絞って解消した。続く試験は本文TextViewのaccessible nameに「本文」を期待したが、実内容を読んでいなかった。[原出力](evidence/t2-initial-gtk-helper-v3.log)。製品を変えず、実本文そのものの照合へ修正して通った。いずれも製品不具合の負対照として扱わない。
- 初期GUI正例の最終入力freezeは1,763 files、SHA256 `65d48cc7a94e6d09ccddb7a1c5b934045310615b3f7577c32d3206d31e05f954`。実行後も一致。これからT2の残りを実装するため、この初期正例を完成版の受け入れへ流用しない。

## T2追補の検証と実回帰（タスクは引き続き未完了）

- 操作ごとの専用結果通知へ変更後、デスクトップ35 lib + 1 binが通過。[原出力](evidence/t2-final-tests-v1.log)。クライアントのソースは初期7件の実行時とbyte/mode一致なので再実行しなかった。この時点の一意なRustケースはT1の32とT2の43、計75。通常native-ui buildも通過。[原出力](evidence/t2-final-build-v1.log) [成果物](evidence/t2-candidate-final-v1.json)。
- 実GTKの同一対象への後続操作について、期日到着後の周期GET応答を保留し、確認済み要求がまだ処理されない間に本文画面が閉じないことを検査した。専用channelの通常binaryで正例→初期通常binaryで負例→同じ専用channel binaryで復帰正例を観測した。[初回正例](evidence/t2-race-initial-positive-v3.log) [負例](evidence/t2-race-control-negative-v3.log) [復帰正例](evidence/t2-race-control-positive-v3.log)。負例の実assertion:

```text
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 316, in main
    assert "確認済みにする" in screen.tree(first.pid), "ACK dialog closed before its request was processed"
AssertionError: ACK dialog closed before its request was processed
```

- 同じPythonコード・RACE_ONLY設定・相対期日条件を適用し、実行ごとに隔離state・UUID・ログイン・現在時刻を生成した。旧/新/サーバーbinaryと試験コードのhash/mode、実行後のソースfreezeが一致した。[整合](evidence/t2-race-control-integrity-v3.json) [試験の実bytes](evidence/t2-race-v3-source.txt)。負例終了時のBrokenPipeは後片付けに伴う出力であり、判定は上の実UI assertion。
- 上記の前に、初期full試験はWMのないXvfbでフォームのフォーカス待ちに失敗した。[原出力](evidence/t2-final-gtk-v1.log)。窓のトップレベルだけを有効化して子の初期フォーカスを観測するよう試験を修正した。次のrace診断はAck保留まで通過したが、後段の親フォーカス復帰で失敗した。[原出力](evidence/t2-race-initial-positive-v2.log)。この診断は正例や負対照の根拠に含めない。
- タイトルとPIDでフォーム・本文・親を有効化する最終v3試験のfull実行でも、確認後の親窓がACTIVEなのに一覧入口のフォーカスを確認できず失敗した。[全状態を含む原出力](evidence/t2-final-gtk-v3.log)。rootは製品の復帰処理を再調査・修正するよう依頼した。失敗した試験を完了扱いにしない。
- 独立T2 R1の結果不明からの復帰不能1件と、上記のフォーカスを修正中。D8で既存要件を具体化し、T2/T3・cross・正式smoke・独立最終レビューはまだ未完了。

## T2完了時の対象検証

- Rustはデスクトップ37 lib + 1 bin、管理クライアント7、T1の32で計77の一意なケース。旧版対照や同じケースの再実行は加算しない。[デスクトップ](evidence/t2-final-tests-v5.log)。最後の変更は予約ボタンの接続条件統一と試験補助であり、正常release buildと下の実画面で検証した。[build](evidence/t2-final-build-v6.log)。
- 通常配布用デスクトップのSHA256は `a5fadf69295b6cbded63e88e35a67b5abcc2a980524907c0cac575bbf2e9fab0`、8,692,424 bytes、mode 0755。サーバーはT1で確定した通常binaryを使った。[成果物](evidence/t2-candidate-final-v6.json)。テスト専用serverではない。
- 最終の実GTK fullは通過。日時/不正日付・未送信取消・本文の実テキスト・明示確認・二端末・起動前の無効状態・Tab/Enterと焦点復帰・背後入力の維持・切断時の入力保持と明示再開・応答喪失作成の照合と送信一回・失効・端末ID維持・サーバー停止中の期日と再起動を観測した。[生出力](evidence/t2-final-gtk-v8.log)。
- ACK/DELETEそれぞれ、要求未転送で対象が残る条件と、実サーバーの確定応答だけを失い対象が消える条件の4組を通した。現在の有無を表示し、結果不明のまま明示解除しても要求を再送せず、同じ窓で新たな明示作成を行えた。ACKでは保留中の削除無効化と解除後の有効化も観測。[生出力](evidence/t2-final-unknown-v8.log)。これはHTTP経路の喪失条件を制御した試験で、物理保存の結果不明を生じさせたものではない。
- 結果不明の本文を表示中のログアウトでも本文を隠して閉じ、親に失効を表示した。[生出力](evidence/t2-final-auth-v8.log)。
- 共通のAT-SPI窓選択補助の変更に対して既存の設定画面も検証した。IPv4/IPv6、二つの実接続先、古い保存の競合、開始済み保存を待つ閉鎖、タイムアウト後の再試行、不正設定の保持が通った。[生出力](evidence/t2-settings-regression-v8.log)。
- fmt check/Python AST、最終1,763 source inputsと成果物・試験コードのhash/modeが一致。通常binaryのcompile時から変わった入力は試験スクリプトだけ。[整合監査](evidence/t2-final-integrity-v8.json)。

### 追加の実回帰の負対照

- 結果不明からの復帰: 同じv8 PythonコードとUNKNOWN_ONLY設定で、修正済み正例→固定した旧v1の実「新しい予約」無効状態による失敗→同じ修正済み正例を観測した。旧UIに新しい説明文がないことは判定理由にせず、閉じた後も新規操作が使えない状態を検査した。[正例](evidence/t2-final-unknown-v8.log) [負例](evidence/t2-unknown-control-negative-v8.log) [復帰正例](evidence/t2-unknown-control-positive-v8.log)。
- 失効中の本文: 同じv7コードのAUTH_UNKNOWN_ONLYで、修正済み正例→固定した旧v4の実本文残留による失敗→同じ修正済み正例を観測した。[正例](evidence/t2-final-auth-v7.log) [負例](evidence/t2-auth-control-negative-v7.log) [復帰正例](evidence/t2-auth-control-positive-v7.log) [個別監査](evidence/t2-auth-control-integrity-v7.json)。
- 焦点復帰: 同じv8 fullで、修正済み正例→固定した旧v1が親ACTIVEでも子の焦点を復帰できない実状態で失敗→同じ修正済みfull正例が通った。[正例](evidence/t2-final-gtk-v8.log) [負例](evidence/t2-focus-control-negative-v8.log) [復帰正例](evidence/t2-focus-control-positive-v8.log)。
- v7で試みた焦点対照は、状態表示の更新中に試験がtreeを二回取得しKeyErrorとなったため、有効な負対照から除外した。[原出力](evidence/t2-focus-control-negative-v7.log)。unknown v7の最初の削除試験も、窓のmap前に操作しようとした補助の競合で失敗した。[原出力](evidence/t2-final-unknown-v7.log)。いずれも製品不具合の証拠として数えず、試験のmap待ちと一回取得を補強した。
- rootが予約ボタンの状態追従について指摘した際は、既存の描画外の更新ループを見落としていた。永久無効化という推定は撤回し、不具合や負対照の発見数に含めない。

各対照は同じ凍結したPythonコードとモード、独立した隔離state/UUID/ログイン/現在時刻を使った。作業ソースに変異を当てず、正常と旧成果物の内容・権限を照合した。[全体監査](evidence/t2-final-integrity-v8.json) [v8コード](evidence/t2-unknown-focus-v8-source.txt) [v7コード](evidence/t2-auth-v7-source.txt)。全体の受け入れではなく、T2のタスク検証の完了として扱う。

実行の原出力（t2-unknown-control-negative-v8）:

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 204, in wait_sensitive
    fixture.until(lambda: node_state(screen, child, name, screen.atspi.StateType.SENSITIVE, expected), timeout=timeout)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_ssh.py", line 34, in until
    assert time.monotonic() < deadline, 'private fixture deadline'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: private fixture deadline

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 602, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 413, in main
    exercise_unknown(screen, desktop, root, a, url, cookie, proxy)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 322, in exercise_unknown
    wait_sensitive(screen, child, "新しい予約")
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 212, in wait_sensitive
    raise AssertionError(f"{name!r} {'disabled' if expected else 'enabled'} or missing; states={states}; tree={list(tree)!r}") from error
AssertionError: '新しい予約' disabled or missing; states=[<enum ATSPI_STATE_FOCUSABLE of type Atspi.StateType>, <enum ATSPI_STATE_SHOWING of type Atspi.StateType>, <enum ATSPI_STATE_VISIBLE of type Atspi.StateType>]; tree=['リマインダー', '', '結果不明です。対象を一覧で確認してください。', '新しい予約', '更新', '入力を再開', '予約', '2026-12-03 07:02:12\u3000unknown ack True（到着済み）', '削除', '届いたお知らせ', 'unknown ack True', '本文を開く', '閉じる']
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 614, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net", "--pid", "--fork", "--kill-child", "--mount-proc", "dbus-run-session", "--", sys.executable, str(Path(__file__).resolve()), *(str(path) for path in paths), "--isolated", *namespaces], env=env, check=True)
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/reminders-primary/candidate-t1-v3/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/reminders-primary/candidate-t2-final-v1/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.
```

実行の原出力（t2-auth-control-negative-v7）:

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 323, in exercise_auth_unknown
    fixture.until(lambda: not screen.tree(child.pid))
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_ssh.py", line 34, in until
    assert time.monotonic() < deadline, 'private fixture deadline'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: private fixture deadline

During handling of the above exception, another exception occurred:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 547, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 354, in main
    exercise_auth_unknown(screen, desktop, root, a, url, cookie, proxy)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 325, in exercise_auth_unknown
    assert not has_body(screen, child, "private pending body", title), "old body remains visible after logout"
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: old body remains visible after logout
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 559, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net", "--pid", "--fork", "--kill-child", "--mount-proc", "dbus-run-session", "--", sys.executable, str(Path(__file__).resolve()), *(str(path) for path in paths), "--isolated", *namespaces], env=env, check=True)
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/reminders-primary/candidate-t1-v3/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/reminders-primary/candidate-t2-final-v4/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.
```

実行の原出力（t2-focus-control-negative-v8）:

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 526, in main
    fixture.until(lambda: any_focused(screen, first, ("保存しました。", "接続中")))
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_ssh.py", line 34, in until
    assert time.monotonic() < deadline, 'private fixture deadline'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: private fixture deadline

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 602, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 530, in main
    raise AssertionError(f"focus did not return to the list entrance; states={states!r}") from error
AssertionError: focus did not return to the list entrance; states={'リマインダー': '[<enum ATSPI_STATE_ACTIVE of type Atspi.StateType>, <enum ATSPI_STATE_ENABLED of type Atspi.StateType>, <enum ATSPI_STATE_RESIZABLE of type Atspi.StateType>, <enum ATSPI_STATE_SENSITIVE of type Atspi.StateType>, <enum ATSPI_STATE_SHOWING of type Atspi.StateType>, <enum ATSPI_STATE_VISIBLE of type Atspi.StateType>]', '': '[<enum ATSPI_STATE_ENABLED of type Atspi.StateType>, <enum ATSPI_STATE_SENSITIVE of type Atspi.StateType>, <enum ATSPI_STATE_VERTICAL of type Atspi.StateType>, <enum ATSPI_STATE_VISIBLE of type Atspi.StateType>]', '接続中': '[<enum ATSPI_STATE_ENABLED of type Atspi.StateType>, <enum ATSPI_STATE_FOCUSABLE of type Atspi.StateType>, <enum ATSPI_STATE_MULTI_LINE of type Atspi.StateType>, <enum ATSPI_STATE_SENSITIVE of type Atspi.StateType>, <enum ATSPI_STATE_SHOWING of type Atspi.StateType>, <enum ATSPI_STATE_VISIBLE of type Atspi.StateType>]', '新しい予約': '[<enum ATSPI_STATE_ENABLED of type Atspi.StateType>, <enum ATSPI_STATE_FOCUSABLE of type Atspi.StateType>, <enum ATSPI_STATE_SENSITIVE of type Atspi.StateType>, <enum ATSPI_STATE_SHOWING of type Atspi.StateType>, <enum ATSPI_STATE_VISIBLE of type Atspi.StateType>]', '更新': '[<enum ATSPI_STATE_ENABLED of type Atspi.StateType>, <enum ATSPI_STATE_FOCUSABLE of type Atspi.StateType>, <enum ATSPI_STATE_SENSITIVE of type Atspi.StateType>, <enum ATSPI_STATE_SHOWING of type Atspi.StateType>, <enum ATSPI_STATE_VISIBLE of type Atspi.StateType>]', '入力を再開': '[<enum ATSPI_STATE_FOCUSABLE of type Atspi.StateType>, <enum ATSPI_STATE_SHOWING of type Atspi.StateType>, <enum ATSPI_STATE_VISIBLE of type Atspi.StateType>]', '予約': '[<enum ATSPI_STATE_ENABLED of type Atspi.StateType>, <enum ATSPI_STATE_MULTI_LINE of type Atspi.StateType>, <enum ATSPI_STATE_SENSITIVE of type Atspi.StateType>, <enum ATSPI_STATE_SHOWING of type Atspi.StateType>, <enum ATSPI_STATE_VISIBLE of type Atspi.StateType>]', '2026-12-03 07:03:56\u3000GTK reminder test（到着済み）': '[<enum ATSPI_STATE_ENABLED of type Atspi.StateType>, <enum ATSPI_STATE_MULTI_LINE of type Atspi.StateType>, <enum ATSPI_STATE_SENSITIVE of type Atspi.StateType>, <enum ATSPI_STATE_SHOWING of type Atspi.StateType>, <enum ATSPI_STATE_VISIBLE of type Atspi.StateType>]', '削除': '[<enum ATSPI_STATE_ENABLED of type Atspi.StateType>, <enum ATSPI_STATE_FOCUSABLE of type Atspi.StateType>, <enum ATSPI_STATE_SENSITIVE of type Atspi.StateType>, <enum ATSPI_STATE_SHOWING of type Atspi.StateType>, <enum ATSPI_STATE_VISIBLE of type Atspi.StateType>]', '届いたお知らせ': '[<enum ATSPI_STATE_ENABLED of type Atspi.StateType>, <enum ATSPI_STATE_MULTI_LINE of type Atspi.StateType>, <enum ATSPI_STATE_SENSITIVE of type Atspi.StateType>, <enum ATSPI_STATE_SHOWING of type Atspi.StateType>, <enum ATSPI_STATE_VISIBLE of type Atspi.StateType>]', '閉じる': '[<enum ATSPI_STATE_ENABLED of type Atspi.StateType>, <enum ATSPI_STATE_FOCUSABLE of type Atspi.StateType>, <enum ATSPI_STATE_SENSITIVE of type Atspi.StateType>, <enum ATSPI_STATE_SHOWING of type Atspi.StateType>, <enum ATSPI_STATE_VISIBLE of type Atspi.StateType>]'}
A connection to the bus can't be made
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py", line 614, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net", "--pid", "--fork", "--kill-child", "--mount-proc", "dbus-run-session", "--", sys.executable, str(Path(__file__).resolve()), *(str(path) for path in paths), "--isolated", *namespaces], env=env, check=True)
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_reminders.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/reminders-primary/candidate-t1-v3/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/reminders-primary/candidate-t2-final-v1/soda-desktop-assistant', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.
```

## T3完了時の対象検証

- デスクトップは39 lib + 1 binが通過し、T1の32・クライアント7と合わせ、このworkで一意なRustケースは79。音声の2件はUTF-8境界と、10,000回のsnapshot/重複/切断/再接続/停止/ミュート/終了に対する有界状態の検証。イベント10,000件をケース数へ加算しない。[生出力](evidence/t3-desktop-tests-v1.log)。
- 通常releaseのデスクトップとサーバーを現行ソースでビルドした。デスクトップSHA256 `ccb86fbb4ef5741bd7ff36d3021e2d26a0028641c7fe8eff5a6285a94b9b1084`、8,817,992 bytes。サーバー `e32ab0eb7370220b18c96bb65ca70ebaf1a231d12c20b17958470ae184185192`、75,140,392 bytes。両方mode0755で、test-supportを有効にしていない。[desktop build](evidence/t3-desktop-build-v2.log) [server build](evidence/t3-server-normal-build-v2.log) [通常pair](evidence/t3-normal-pair.json)。
- 全経路の通常pairスモークが通過した。GTKの期日前/到着後削除・届いた本文の維持・Escapeで未確認を残す閉鎖・Shift+Tab・次行への焦点、実COREの音声、停止/ミュート/通信断/認証失効/窓閉鎖/SIGINT/SIGTERMに加え、結果不明4条件・結果不明の本文からのログアウトを、それぞれ隔離した実サーバーで確認した。[生出力](evidence/t3-all-gtk-voice-v2.log)。
- 音声は、同一期日の新着2件の件数と最新の見出し/本文を期待する固定文にし、別の隔離dataで実COREから生成したWAVを検査した。GTKが起動した実CLI/ALSA file-nullのPCMが一致し、末尾に許容する少量の無音以外を追加していないことを確認した。起動時無効、重複更新とミュートで再生されないことは、出力のmtime/hashでも検査した。音声設定が不正でも本文を開いてACKできた。スピーカーには送っていない。
- 制御したPython worker/blocked aplayを使う所有試験は、実CORE/PCMの証拠と区別した。追加の限定実行では、aplayの親が実 `soda voice speak` であり、CLI環境にSODA_SESSIONと試験用sentinelがないことをキーだけで検査した。Python親は再生前に消滅し、推論子は稼働していない。停止/ミュート/切断/失効/閉鎖/各signalごとにCLIとaplay親の `/proc` 消滅、孫と推論子の非稼働を確認した。[生出力](evidence/t3-voice-ownership-v3.log)。
- fmt check・Python AST・shell syntax・差分の空白検査が通過した。[fmt](evidence/t3-fmt-check-v3.log)。source1,764件と通常pairのhash/modeが実行後も一致し、ビルド時から変わったのは停止観測等の試験スクリプト2件だけ。[最終監査](evidence/t3-final-integrity-v3.json)。
- Linux向けのoffline依存解決が成功し、既存のnix 0.31.3をdesktopへ追加した。全プラットフォームのmetadataは未キャッシュのmacOS依存をoffline取得できず失敗したためLinuxに限定した。これは製品テストや負対照の失敗に数えない。packageのversion/source/checksumは全て維持した。[記録](evidence/t3-dependency-resolution-v1.json)。
- 初稿の無制限キュー等は実行前の静的点検で是正した。未実行の旧案を「失敗した負対照」とは扱わない。T3の実行検証では失敗はなかった。T1/T2で確定した実回帰の4組と保存/期限の対照は前述の原出力を維持する。

正式な全体判定は、全taskのcross・外部worktreeの固定通常pairによるsmoke・独立最終レビューを通した後に記録する。Linux以外の画面や物理ファイルシステムの結果不明を観測したという主張はしない。

## 正式test R1（コミット済み外部worktree）

コミット `fac64e7833b64d67e796cc4e9d72a850cb426930` を `/workspaces/sodashiitsu-rust-smoke-desktop-reminders` にdetached checkoutし、同じ固定通常release pairを使用した。`aidev smoke` はexit0。1,764 source inputsとharness67 inputs、HEAD、両binaryのhash/modeが実行前後で一致した。一時的なsmokeCommands指定は元のbytes/modeへ完全復元した（SHA256 `8f2a5ad95549fd9884831095a743357d77026a339bde1fe32cf6571b5413033e`、0644）。[正式receipt](evidence/formal-smoke-r1.json)。

通常のsmokeCommandsへ常時追加しない理由: 本入口の全検証には、Linux GTK、実CORE/Python、隔離ALSAの明示環境が必要になる。永続の再現入口は `scripts/smoke --desktop-reminders` とし、このworkの正式実行で固定pairと隔離環境を明示して選択した。製品のbuild/installをスモーク中に実行していない。

### 受け入れ基準の正式判定

| AC | 判定 | 根拠 |
|---|---|---|
| AC1 | pass | 厳格なwire/時刻・容量のunitと実API、実GTKの入力/不正日付/一回到着、期限処理はモデル/PTY起動なしというsource確認。 |
| AC2 | pass | 期日前の削除確定と期日越えの到着なし、到着後削除でも本文が残ることと明示ACKを実GTK/実APIで確認。 |
| AC3 | pass | 同じstate/端末IDの再起動、期日前のサーバー停止を検査し、停止中の期日後の到着とACKを確認。 |
| AC4 | pass | 実GTK二インストール、HTTPの別端末ID/対象の食い違いと無認証/失効の拒否。UUIDをcredentialとせず通常loginで認可する。 |
| AC5 | pass | 保存前失敗/制御した保存結果喪失、実HTTP応答喪失後の有無4条件/再送なし/明示解除、失効時の本文非表示。物理FSの不明結果は誘発していない。 |
| AC6 | pass | T1の同一実サーバーで一般コマンド予約とリマインダー、既存関連23件。一般schedule契約を変えていないsource確認。 |
| AC7 | pass | 実COREからの期待PCMとGUI/実ALSA出力の一致、2件の新着/最新本文、初期無効/重複抑止/ミュート、制御した別fixtureでCLI/Python/playerと子の退役・資格情報非継承。 |
| AC-I1 | pass | 未送信フォーム取消、本文をEscapeで閉じても未確認の維持、明示ACK。 |
| AC-I2 | pass | 保存/削除/ACKの実操作、入力保持と結果不明の明示解除をGET/送信数で照合。 |
| AC-I3 | pass | X11の実キーで日時入力・Tab/Enter・Shift+Tab/Escapeと本文/ACKの一巡。 |
| AC-I4 | pass | 入力/本文の初期焦点と、閉じた後の一覧入口/残る次行への焦点復帰。 |
| AC-I5 | pass | 背後の設定ウィンドウに入力中の到着/再接続で入力先を維持し、実入力の続きも一致。 |

正式起動確認の原出力:

```text
smoke: 20261203-native-desktop-reminders
$ cd /workspaces/sodashiitsu-rust-smoke-desktop-reminders && ./scripts/smoke --desktop-reminders
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust-smok" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[19]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust-smok" label="kernel")
dbus-daemon[19]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.6' (uid=0 pid=29 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 55
ok GTK confirmed deletion, retained body, Escape and next-row focus
ok GTK voice initial off and real CORE ALSA file/null playback
dbus-run-session: ignoring unknown child process 269
dbus-run-session: ignoring unknown child process 277
dbus-run-session: ignoring unknown child process 285
dbus-run-session: ignoring unknown child process 295
dbus-run-session: ignoring unknown child process 314
dbus-run-session: ignoring unknown child process 332
dbus-run-session: ignoring unknown child process 350
ok GTK stop, mute, disconnect, logout, close and signals reap blocked player descendants
ok GTK reminder creation, delivery, acknowledgement and installation isolation
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust-smok" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[18]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust-smok" label="kernel")
dbus-daemon[18]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=28 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 48
ok unknown ACK and DELETE reconciliation without replay
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust-smok" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[17]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust-smok" label="kernel")
dbus-daemon[17]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=28 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 48
ok unknown ACK closes private body on logout without replay
smoke: pass (exit 0)
```

正式test R1では失敗が発生していない。過去のcoding時の失敗・無効な補助の対照・有効な負対照は上の記録と原出力を維持する。対象はLinux、選択した関連Rust79件は全てpassed/failed0/ignored0。formal smokeもskipを申告していない。
