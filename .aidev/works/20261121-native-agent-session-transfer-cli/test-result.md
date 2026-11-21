# 検証 · 会話の引き継ぎCLI

## T1 応答の検証

`cargo test --offline --locked -p sodashitsu-protocol --features json` はライブラリー73件、フレーム5件、 JSON 9件が成功。実際のサーバーの出力から作ったfixtureで、元の会話・ペイン・種類の違い、受領名とUUID、片の64KiBと終端、base64、位置、現行の登録結果と固定argvを確認した。

## T2 現行WSと期限

期限が来てもI/Oを先にpollする旧実装では、すでに期限の来た同一pollで処理を受け付けた。

```text
---- handoff::socket::tests::expired_deadline_precedes_ready_transport_on_the_same_poll stdout ----

thread 'handoff::socket::tests::expired_deadline_precedes_ready_transport_on_the_same_poll' (1535142) panicked at crates/sodactl/src/handoff/socket/tests.rs:183:5:
assertion `left == right` failed
  left: Some("ready")
 right: None
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    handoff::socket::tests::expired_deadline_precedes_ready_transport_on_the_same_poll

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 55 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

修正後のsocket試験5件が成功。実HTTP Upgrade、subprotocol、現在のwelcome、制御フレームと状態通知、正しいIDとサイズ、実Close、期限前に保留した処理を期限後に再pollしないことを確認した。

## T3 送信元と選択先

`cargo test --offline --locked -p sodactl --bin sodactl handoff::` の8件が成功。通常報告をworkspace・pane・runで照合し、現在の種類と会話IDを確認する。Bの選択直後に状態読取りが旧scopeを拒否する実HTTPの試験で、正しいIDの経路とヘッダー、選択1回と再選択0回を観測した。対象PJは接続先のパス文法で検査し、CLIを実行するOSの絶対パスの規則と分けた。

## T4 CLI入口と受領効果

`cargo test --offline --locked -p sodactl --bin sodactl handoff::` は11件成功。最後の片の後のAの通常HTTPと、送受先の実WSで、Aの報告変更では完了を送らず、Bの受領拒否では登録を送らないことを検証した。確定・登録の効果と終了コードの表も検証した。隔離A/Bと実OpenSSHでCLI通常系（両エンジン、既存ID、未登録）を開発用CLIで先行確認し、配布版と失効をT5で検証する。

## T5 実OpenSSHの先行確認

開発用CLIとテスト用A/Bで、両エンジンの原文・既存履歴・未登録、Aの書き出し応答前の報告更新、Bの公開前切断・受領応答喪失・履歴登録応答喪失・PJ変更、転送中のA報告・run変更とB物理接続変更を確認した。Aのrun切替は、同じ認証セッションのWS接続を使って通常の停止を要求し、開始後の状態APIで新runを確かめた。Bへの実中継を観測し、受領確定と履歴登録の回数を照合した。

## Cross R1で見つけた不具合の再現

同一パスでPJ実体を入れ替え、受領済みディレクトリーを新しい方へ移した。修正前のCLIを保存し、修正後のBと同じ隔離fixtureに接続した。受領を同じWSの公開に結びつけるフラグが無いと、新しいPJでも履歴を配置して終了0になった。

```text
Traceback (most recent call last):
  File "<string>", line 1, in <module>
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_handoff.py", line 318, in interrupted
    result = output(child, 1)
             ^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_handoff.py", line 127, in output
    assert process.returncode == code, (process.returncode, stdout, stderr)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: (0, b'{"directory":".soda/agent-memory/3df9d509-1d6d-4db7-8cad-489825bf574f/handoff-ae688781-5eb5-4e87-9d86-23772ef73a12","kind":"claude","machine_id":"e596ce59-0686-4f46-b067-0c34115f455c","native_path":"/tmp/soda-native-agent-import-3pvz1nsm/home-B/.claude/projects/-tmp-soda-native-agent-import-3pvz1nsm-project-B/11111111-1111-4111-8111-111111111111.jsonl","project_dir":"/tmp/soda-native-agent-import-3pvz1nsm/project-B","receipt_id":"ae688781-5eb5-4e87-9d86-23772ef73a12","resume_argv":["claude","--resume","11111111-1111-4111-8111-111111111111","\xe4\xbd\x9c\xe6\xa5\xad\xe5\x85\x88\xe3\x81\xaf/tmp/soda-native-agent-import-3pvz1nsm/project-B\xe3\x81\xa7\xe3\x81\x99\xe3\x80\x82/tmp/soda-native-agent-import-3pvz1nsm/project-B/.soda/agent-memory/3df9d509-1d6d-4db7-8cad-489825bf574f/handoff-ae688781-5eb5-4e87-9d86-23772ef73a12/SODASHITSU-HANDOFF.md\xe3\x81\xa8\xe5\x90\x8c\xe3\x81\x98\xe3\x83\x95\xe3\x82\xa9\xe3\x83\xab\xe3\x83\x80\xe3\x83\xbc\xe3\x81\xae\xe3\x83\xa1\xe3\x83\xa2\xe3\x82\x92\xe8\xaa\xad\xe3\x81\xbf\xe3\x80\x81\xe7\x8f\xbe\xe5\x9c\xa8\xe3\x81\xae\xe7\x92\xb0\xe5\xa2\x83\xe3\x81\xa7\xe4\xbd\x9c\xe6\xa5\xad\xe3\x82\x92\xe5\x86\x8d\xe9\x96\x8b\xe3\x81\x97\xe3\x81\xa6\xe3\x81\x8f\xe3\x81\xa0\xe3\x81\x95\xe3\x81\x84\xe3\x80\x82"],"session_id":"11111111-1111-4111-8111-111111111111","status":"installed","warnings":["incomplete_tail"],"workspace_id":"093d8035-b746-473d-bc3c-bd4e04866675"}\n', b'')
```

修正後は、置き換えられたPJへの履歴登録を拒否し、同じ受領アーカイブを読み戻せた。応答喪失2件ではCLIのB側WSを閉じた後、同じ物理OpenSSH接続で別のscopeを開いた。3件とも終了1で公開要求の再送は0回。

```text
ok handoff CLI: project-instance-change; archive=1, history=0, no replay
ok handoff CLI: archive-reply; archive=1, history=0, no replay
ok handoff CLI: install-reply; archive=1, history=1, no replay
```

## 配布候補 80f06d8c の検証

作業フォルダ外のクリーンな detached worktree を使い、releaseの対象テスト280件が成功した。CLI 109、protocolとdomain 127、work_transfer 24、import_ws 13、runtime結合7。 `import_ws` の計測用B 1件は通常のテストランナーで無視され、実OpenSSHの起動確認から実行した。

## 受け入れ基準ごとの判定

- AC1 合格。A/Bの配布CLIと実OpenSSHで両エンジンの原文、64KiBの境界、64片を超えるClaude転送、メモ2件とその送信順、転送元のバイト列、アーカイブのSHA-256、Bの設定済みPJと固定argvを照合した。
- AC2 合格。新規・既存・登録不可は単一のJSONと終了0。既存履歴を保持し、登録不可でもBの受領原文を読めた。利用方法と終了コードを利用者向け文書に記した。
- AC3 合格。Aの開始応答前に報告が変わるとBへの受領開始は0回。最初の片以降のAの報告・run、Bの物理接続の変更で確定と登録は0回。受付前のPJ設定変更は確定1回・登録0回、両公開物0件。公開済み受領を同じパスの別実体へ移すと登録を拒否し、アーカイブ1件・履歴0件。CLIの引数検査とBの選択scopeの結合テストも通過した。
- AC4 合格。受付前の物理切断では再選択後にアーカイブと履歴は各0件。受領応答と登録応答を個別に失うと、同じ物理接続でそれぞれ1件と0件、1件と1件を読めた。すべて終了1で、要求の再送は0回だった。

## 起動確認

```text
smoke: 20261121-native-agent-session-transfer-cli
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-session-handoff
ok handoff CLI: Claude and Codex bytes, ordered memories, cwd, fixed argv and existing history
ok handoff CLI: archive-only result with the verified receipt and no native history
ok handoff CLI: A report changed before the export reply; B received no upload
ok handoff CLI: disconnect-before; archive=0, history=0, no replay
ok handoff CLI: archive-reply; archive=1, history=0, no replay
ok handoff CLI: install-reply; archive=1, history=1, no replay
ok handoff CLI: project-change; archive=0, history=0, no replay
ok handoff CLI: project-instance-change; archive=1, history=0, no replay
ok handoff CLI: source-change; archive=0, history=0, no replay
ok handoff CLI: source-run; archive=0, history=0, no replay
ok handoff CLI: connection-change; archive=0, history=0, no replay
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodactl
test result: ok. 63 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.01s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.28s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.01s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-protocol -p sodashitsu-domain --features sodashitsu-protocol/json
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 73 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-session-install
ok isolated OpenSSH: Claude and Codex installed only on B; A and B receipt bytes unchanged
ok isolated OpenSSH: disconnect-before; selected B settles with 0 history and intact receipt
ok isolated OpenSSH: change-project; selected B settles with 0 history and intact receipt
ok isolated OpenSSH: disconnect-after; selected B settles with 1 history and intact receipt
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib runtime::work_transfer
test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 978 filtered out; finished in 1.38s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib import_ws::
test result: ok. 13 passed; 0 failed; 1 ignored; 0 measured; 988 filtered out; finished in 0.71s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --test runtime
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-session-import
ok isolated OpenSSH: A Claude/Codex -> B archive, real bytes/notes, method-limited 64KiB input and same-receipt retry
ok isolated OpenSSH: B verified every byte, physical disconnect before publication, old receipt rejected
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-session-export
ok isolated OpenSSH: A/B Claude and B Codex snapshots, complete bytes and SHA-256, stale chunk and old ID rejected
$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 11 本)
```

## 未検証の穴

起動確認のAはループバックHTTPを使った。HTTPSと独自CAの引数はCLIの既存クライアントを再利用して設定検査を確認した。Claude Code・Codexのプログラム実体を起動する代わりに、固定版と同じ記録、実フック報告、実PTYで両側の効果を検査した。

## 最終R1の指摘を再現

配布候補 `80f06d8c` の実Aと、上流の実中継を計測するBを使った。Bが最初の片を受け取った時点でAの会話報告を更新し、Bへ送られた片の数を調べた。修正前は原文とメモの片を合わせて4回送っていた。

```text
Traceback (most recent call last):
  File "<string>", line 1, in <module>
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_handoff.py", line 324, in interrupted
    assert methods.count('work_import_chunk') == 1, methods
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: ['work_import_start', 'work_import_chunk', 'work_import_chunk', 'work_import_chunk', 'work_import_chunk']
```

同じWSの応答受付直前に報告を替える回帰試験も追加した。別作業ツリーの `80f06d8c` に試験だけを置いた状態では、旧片を応答して失敗した。別作業ツリーは検査後に試験を元へ戻し、内容が一致することを確認した。

```text
$ cargo test --release --offline --locked -p sodashitsu-server --lib agent_transfer_socket_withholds_a_ready_chunk_when_its_report_changes
   Compiling sodashitsu-server v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/server)
    Finished `release` profile [optimized] target(s) in 2m 22s
     Running unittests src/lib.rs (target/release/build/sodashitsu-server/34b82f8e5a5aa99e/out/sodashitsu_server-34b82f8e5a5aa99e)

running 1 test
test runtime::panes::hub::topology::tests::reports::transfer_ws::agent_transfer_socket_withholds_a_ready_chunk_when_its_report_changes ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::transfer_ws::agent_transfer_socket_withholds_a_ready_chunk_when_its_report_changes stdout ----

thread 'runtime::panes::hub::topology::tests::reports::transfer_ws::agent_transfer_socket_withholds_a_ready_chunk_when_its_report_changes' (1669445) panicked at crates/server/src/runtime/panes/tests/agent_transfer_ws.rs:53:5:
assertion `left == right` failed
  left: Null
 right: Object {"code": String("agent_changed")}
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::transfer_ws::agent_transfer_socket_withholds_a_ready_chunk_when_its_report_changes

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1002 filtered out; finished in 0.06s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後の開発ビルドは実WSの書き出し試験6件が成功した。報告が変わる前に読んだ片を送信せず、同じ書き出しIDから次のメモを読めないことを観測した。

## 最終候補 8e700e27 の再検証

別作業ツリーのreleaseで対象40件が成功した。修正範囲のwork_transfer 24、書き出しWS 6、物理接続への結線3、runtime結合7。起動確認8本では配布CLIの全ケース、元runを止めるか報告を変えた後にBが追加の片を受け取らないこと、既存のA/B双方の書き出しを検証した。先の配布候補のCLI・protocol・domain・受領/登録回帰も上記記録に含む。

```text
smoke: 20261121-native-agent-session-transfer-cli
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-session-handoff
ok handoff CLI: Claude and Codex bytes, ordered memories, cwd, fixed argv and existing history
ok handoff CLI: archive-only result with the verified receipt and no native history
ok handoff CLI: A report changed before the export reply; B received no upload
ok handoff CLI: disconnect-before; archive=0, history=0, no replay
ok handoff CLI: archive-reply; archive=1, history=0, no replay
ok handoff CLI: install-reply; archive=1, history=1, no replay
ok handoff CLI: project-change; archive=0, history=0, no replay
ok handoff CLI: project-instance-change; archive=1, history=0, no replay
ok handoff CLI: source-change; archive=0, history=0, no replay
ok handoff CLI: source-run; archive=0, history=0, no replay
ok handoff CLI: connection-change; archive=0, history=0, no replay
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib runtime::work_transfer
test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 979 filtered out; finished in 1.27s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib agent_transfer_socket
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 997 filtered out; finished in 0.34s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib transfer_ownership::
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 1000 filtered out; finished in 0.47s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --test runtime
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-session-export
ok isolated OpenSSH: A/B Claude and B Codex snapshots, complete bytes and SHA-256, stale chunk and old ID rejected
$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 8 本)
```
