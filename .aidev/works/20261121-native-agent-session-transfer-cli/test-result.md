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
