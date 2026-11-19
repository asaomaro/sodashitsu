# 検証記録 — 操作元の担当起動

## 開発中の確認

別マシンの起動APIを実ソケットで呼び出す試験4件が通過した。同じ操作の再送、別画面からの照会拒否、実PTYの引数とrun、Bが引き受けた直後の応答喪失と再送の計数、保存後のBプロジェクトの置換、確定前のA画面の切断を確認した。既存のローカルとBの受け渡しを含むサーバー側45件も通過した。個別SDKの2件は配布用の実SSH試験で同じSDKを実行する。

## 失敗の証跡

開発段階の起動試験で、拡張のカタログキーを使って公開一覧の依頼を選んだため、試験の選択で停止した。Rust SDKとNode SDKそれぞれが受け取った依頼IDで選択し、結果を公開一覧と突き合わせるよう修正した。

```text
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_machine_operator.py /tmp/soda-native-live-external-omw5fkrr/worktree/target/release/soda /tmp/soda-native-live-external-omw5fkrr/worktree/target/release/examples/operator_request /home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin/node
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator.py", line 336, in <module>
    main()
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator.py", line 313, in main
    restored = check_operator(aurl, atoken, astate, peer, workspace, rust_rows + node_rows,
               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator.py", line 246, in check_operator
    candidates = [next(row for row in rows if row['extension'] == kind) for kind in ('user:rust', 'user:node')]
                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
StopIteration
```

修正後の同コマンドで、両SDKから1件ずつ実PTYを起動し、2件のペインを再起動後に通常シェルとして開くところまで確認した。

既存のVueの接続を追ったところ、サーバーが実際に返す `operator-requests-v1` を応答の型が拒否していた。修正前に回帰試験で再現し、実際の出力を以下に記録した。[負対照の全出力](negative-web-capability.log)

```text
$ pnpm --dir web exec vitest run tests/machine.test.ts -t 'advertises the operator request service'
 FAIL  tests/machine.test.ts > current machine contract > opens a machine that advertises the operator request service
AssertionError: promise rejected "Error: machine_unavailable { …(2) }" instead of resolving
```

修正から機能識別子を受理する差分だけを取り除いたソースは、負対照時の `machine-model.ts` とSHA-256 `44ba8c1b46b9fe5654f8e5169c9514fd49f8d62e1eb1645b1d6ba761fe10d20b` が一致する。修正後はVueの対象28件、型検査、配布アセットのビルドが通過した。

独立レビュー後に、Aが起動を確定し実PTYへ入る直前で止めて、作業ディレクトリを0755にするとCLIを起動できた。生の出力を記録した。修正後の同じ実A/Bソケット試験では葉と上位ディレクトリの両方で `failed / project_changed` となり、実行マーカーもなかった。A/Bの対象5件が通過した。[負対照の全出力](negative-pty-privacy.log)

再検証の1回目は担当起動の配布試験が通り、その後の既存SSHフィクスチャがホスト鍵拒否の箇所でリセットを観測して終了した。隔離ビルドの製品と試験のソースを保ったまま同じ検証を再試行し、最後まで通過した。[全出力](external-machine-operator-r3.log) [検証情報](external-machine-operator-r3.json)

```text
Socket exception: Connection reset by peer (104)
Traceback (most recent call last):
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_machine_ssh.py", line 768, in <module>
    assert not peer.errors and peer.executions == accepted_links and len(peer.processes) == accepted_links
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
smoke: fail (exit 1)
```

## 受け入れ基準ごとの判定

- AC1 pass — 現行ログインと通常のWebSocketでのみ操作を受理し、選択した物理接続、応答の欄、同じ操作IDの再取得、別画面の拒否を確認した。
- AC2 pass — 両SDKの依頼から保持済みの64 KiBの本文をAの固定CLIへ単一引数として渡した。実PTYのrunと応答が一致し、保存文書は指示を含まなかった。子がCLIを実行する直前の権限変更も拒否した。
- AC3 pass — B引受確定後に応答を失うケースでAの状態は `unknown`、Bの実受信は1回だった。Bプロジェクトを差し替えた場合と初回承認のA画面を切断した場合は、確定前に起動を止めた。
- AC4 pass — Linuxの隔離配布用で実OpenSSHとRust/NodeのSDK、実PTY、停止、通常シェルの復元が通過した。同時の2回の承認は、各依頼につき1回のB引受、1回の照合、Aの1回の起動になった。CLIがなければ既知の失敗を返し、ペインの構成と実行回数は変わらなかった。Vue修正後は、実ChromiumでSSH先を開き、入力が遠隔ペインに届き、既存の画面切替と再接続が機能することを確認した。

## 起動確認

製品 `c20014d` を専用の外部worktreeと出力先で検証した。Rust865件、Node12件、実起動3本が通過した。個別SDKの既存ignored2件は、実SSHの試験で同じRust・Node SDKの実行例を別プロセスとして確認した。恒久smoke51件を同じバイト列に復元し、外部worktreeに追跡差分がないことを確認した。[全出力](external-machine-operator.log) [検証情報](external-machine-operator.json)

```text
smoke: 20261119-native-machine-operator-launch
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-operator
smoke: pass (exit 0)
```

Vueに機能識別子を追加した製品 `be008af` を、同じ専用worktreeでビルドし、Vue137件とChromium5件が通過した。既存のOpenSSHのブラウザー試験は、配布アセットと実サーバーが配信するデータの一致も確認した。外部worktreeに追跡差分がなく、恒久設定51件を元のバイト列へ戻した。[全出力](external-machine-web.log) [検証情報](external-machine-web.json)

```text
smoke: 20261119-native-machine-operator-launch
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-web
smoke: pass (exit 0)
```

最後の製品 `3f68544` は、同じ隔離worktreeで変更に関係するRust 140件と実起動2本が通過した。PTYと起動準備の単体、既存のローカル操作を含むサーバー試験、5件のA/BのHTTP試験を検証し直した。実起動は拡張の担当起動と既存のOpenSSHの2本。機能識別子とアセットは `be008af` 以降同じため、Vueは上の検証結果を使う。恒久smoke51件は同じバイト列に復元した。[再検証の全出力](external-machine-operator-r4.log) [再検証の検証情報](external-machine-operator-r4.json)

```text
smoke: 20261119-native-machine-operator-launch
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && sh /tmp/soda-native-machine-operator-r3-release.sh
smoke: pass (exit 0)
```

## 静的検査

変更したRustファイルの整形と、製品差分の `git diff --check` は通過した。Clippyのserver限定実行は完了し、起動ジョブのenumのサイズ差と既存コードの警告が残った。警告をすべてエラーにすると、未変更の `crates/protocol/src/pane_invocation.rs:55` の `chunks_exact_to_as_chunks` で止まる。

## この工程の検証範囲

SSHの2台は隔離した同一Linux利用者のプロセス。Aの固定CLIの代わりに検証用プログラムを起動し、指示、PTY、runと停止を外側から観測した。Aから承認するVueの操作画面と接続先への作業ツールは後続の工程で扱う。
