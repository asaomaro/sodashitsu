# テスト結果: 別マシンの公開API・転送・CLI（実装中）

## T1 管理一覧、変更、receipt、scope
- Rust 関連115件と実HTTP2件が成功。所有者の違い・旧boot・strict object/重複・Host/Origin・世代・保存不整合・既知receiptの再観測を確認。最初の表示検査のキー件数は試験自身の数え誤りで、期待するキーを列挙して修正した。
- 実 OpenSSH と Rust サーバ2台で公開 GET machines の current boot/peer/応答時刻、実 scope 発行、同じ利用者の再利用、別利用者の分離、未ログインと旧世代の拒否を確認。既存の恒久 `--machine-ssh` に組み込んだ。
- 5件の負対照をコンパイル成功・指定FAILED・元のbytes/SHA復元で確認。生ログは `negative/t1/`。production check warnings=0、整形/差分/スクリプト構文検査が通過。
- HTTP/WS転送、metadata、CLI、正式外部target smoke は後続の工程に残る。

## T2 スコープ固定の HTTP 転送
- machine関連119 / HTTP 4 / bridge 56件が成功。実経路の送信前と送信後の切断、未送信DATAの破棄、他channelの生存、JSON・固定エラー・許可経路・転送ヘッダを確認。
- 実OpenSSH + Rust 2台で、両方に同じpane UUIDがあってもAのlocal状態とは異なるBのstateを取得でき、実Bでworkspace作成201、確認済み404を保持。別owner、再帰や不許可の経路、percent encodingを拒否。末尾のSSH dataで相手が先に正常終了する場合、fixtureは残留pipeを読み切り、実bridge exitを検証する。
- 7件のguardと、R2物理DATA境界の2件を個別に変え、コンパイル成功→指定FAILED→SHA/bytes復元。生ログは `negative/t2/`。production check/fmt/diff/smokeスクリプト構文を確認。
- R2修正後の実起動確認は `t2-ssh-http.log`。WS/summary/CLIと外部独立targetの正式検証は後続。

## T3 スコープ固定の native WebSocket
- 関連122件。握手の受信上限、未成立のブラウザupgradeの有界所有、実duplexで自動Pongの出力が止まった場合の期限を検証。3件のguardを個別に変え、コンパイル成功→指定FAILED→bytes/SHA復元。生ログは `negative/t3/`。
- 実OpenSSH + Rust 2台で、soda.v1・welcome・state read・実pane subscribe/ACK・入力後の端末表示・resize・Ping/Pongと通常Closeを確認。Aの接続ID、別B realmの実接続ID、古いrun、別のlocal caller、不正subprotocolを拒否。ログアウト後も別のlocal callerのBソケットが動作し、Bの実PTYは維持された。
- 生ログは `t3-ssh-native-ws.log`。production check/fmt/diff/スクリプト構文を確認。summary/CLI・Vueと正式外部targetの受入は後続。

## T4 共有概要と通常 WebSocket の購読
- machine 127、HTTP 4、WS 3、bridge 56 の計190件が成功。概要parse、購読のcoalesce、実保存/manager更新、通知前の実mux切断、summaryだけの期限前更新を検証。
- 4件の制限をそれぞれ変更し、コンパイル成功→指定FAILED→bytes/SHA復元を確認。生ログと復元SHAは `negative/t4/`。
- 実OpenSSH + Rust 2台で、無購読時の概要IOなし、同じBの概要を2購読者で共有、Bのworkspace追加の配信、最後の解除後の実B RealmClosedとチャネル終了、再購読時の異なるチャネル、B privateでの再帰拒否を確認。生ログは `t4-ssh-metadata.log`。実別UIDのprocess試験と正式外部worktreeは後続。

## T5 sodactlの管理と接続先の読み取り
- CLI回帰52件とプロセス境界14件が成功。3件の独立負対照でbuild成功・該当ケース失敗・元bytes/SHA復元を確認した。
- 実OpenSSH + Rust 2台でlist/add/replace/rename/enable/disable/remove/reconnect/statusと終了済みcancelの拒否を確認。mockで有効なcancelの受付と同一IDを確認。実A/Bに同じpane UUIDがある状態で、既存local stateと対象Bのstate、pane info/statusを区別した。
- listのrevisionが進んだ後も、元の3値で同一操作のreceiptを取得できた。不正応答では変更後の結果を不明として元IDを返し、再送しない。生ログは `t5-*.log` と `negative/t5/`。

## T6 結合試験の入口と手順
- `./scripts/smoke --machine-ssh` にrelease CLIの境界試験と実B読み取り・管理操作を追加した。aidevの既存の登録項目が新しいCLIを実行するため、同じコマンドを設定に重複登録しない。
- シェルとPythonの構文確認、T5の実サーバーとCLIの結合を確認済み。コミットしたrelease成果物を使う独立worktreeの正式検証はtest工程で実行する。

## 横断点検の修正
- 関連machine 130件、bridge 56件が成功。実Unix streamで先頭が0バイトのまま取消、先頭1バイトを観測後に取消、mux停止通知前の発行済みスコープとWS受付の拒否を確認。3件の負対照の生ログと復元SHAは `negative/cross/`。

## 正式な起動確認
- 対象は製品コミット `0b874dceb0728213ac697e5b70dd1a5d18e61359`。独立worktree・独立Cargo target・専用HOME/設定でrelease成果物を起動した。Rust 676件、実ブリッジprocess 12結果、CLI境界14件、実A/B・OpenSSH 6接続が成功。正式記録は `external-ssh-proxy.log` と `external-ssh-proxy-env.json`。実行後に設定33項目の元バイトと外部worktreeの追跡差分なしを確認した。

```text
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-ssh
{"cli_receipt_boundaries": 9, "cli_remote_scope_and_input_boundaries": 4, "cli_redirect_denied": true, "cli_no_post_replay": true}
{"scope": "actual A/system OpenSSH/native stdio bridge/actual B; Linux, kernel peer, scoped HTTP and WS", "a_server_processes": 4, "b_server_processes": 1, "native_bridge_processes": 6, "authenticated_links": 6, "actual_cli_management_and_scoped_reads": true, "hostkey_rejection_cases": 1, "actual_hello_and_ping_pong": true, "a_stop_joins_ssh_children": true, "native_restart_preserves_profile_ids": true, "b_pty_run_preserved": true, "private_home_config_keys_known_hosts": true, "actual_management_scope_open": true, "actual_scoped_http": true, "same_uuid_isolated": true, "actual_scoped_ws": true, "logout_other_owner_preserved": true, "foreign_b_realm_input_denied": true, "actual_summary_demand_and_changes": true, "actual_second_uid_process_tested": false}
smoke: pass (exit 0, 2 本)
```

## 受け入れ基準との対応
- AC1・AC2: 認証後の通常管理、起動ID・revision、実状態の一覧/概要、OpenSSHと実接続先からの情報を確認。
- AC3・AC4: 元のcallerとBの実scope/peer/run/WS leaseを保持し、同UUIDでも別の操作先として扱う。別caller/古い世代/不正経路を拒否。
- AC5: Linuxの実Rustサーバー2台でHTTP・WS・端末入力/resize・CLIを確認。この子での判定は公開APIとCLIまで。
- AC6・AC7: 不明応答を再送せず、未送信/実送信後を区別する。元のscopeの消失・終了・購読解除時の実I/O回収とBのPTY継続を確認。
- AC8・AC9: 有界データ・固定形式・実回線とチャネルの上限、待機時に概要IOが発生しないことを確認。
- AC10: 最小CLIヘルプと利用手順、恒久の起動コマンド、検証環境と残範囲を記録。

## 失敗の証跡
正式試験ランナーを外部worktreeから直接実行した初回は、追跡対象外の作業カーソルが無く、テスト開始前に停止した。管理側は作業ツリーの現在のaidevを使い、子プロセスの作業ディレクトリを外部worktreeに変更して通過した。

```text
aidev: 対象作業が不明です（.aidev/current 無し）。aidev new か slug 指定を。
```

## 未検証の穴
- served Vue・ブラウザーでの画面操作と実A/Bを使った統合は05-uiと親のT6が担当する。実別UIDプロセスはこの環境では起動していない。カーネル由来のUnix peerの境界と既存の期待UID差し替え拒否を検証した。
- Linux以外の稼働、全CLI/TUI、性能測定と配布は上位の担当工程に残る。

## 最終独立レビューの修正
- スコープの関連25件が成功。実Unix muxで、同じB 503応答を変更操作で結果不明、読み取りで確認済みとして扱うことを確認。
- 実OpenSSHとBの大きな現行状態ファイルを用い、1 MiB超の `state_read` と実操作後の `state_changed`、その後の端末購読と入力を確認。
- 二つの修正をそれぞれ外し、ビルド・該当ケースの失敗・元bytes/SHA復元を確認した。記録は `negative/review-r1/`。

### 修正後再試験の失敗
別の利用者がログアウトすると、共有SSH上の継続中のWebSocketにEOFが届いた。完全ログは `external-ssh-proxy-r2.log`。

```text
smoke: 20261118-native-machine-connections/04-proxy
note: 起動確認は work 全体の性質なので、記録は親 20261118-native-machine-connections に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-ssh
{"cli_receipt_boundaries": 9, "cli_remote_scope_and_input_boundaries": 4, "cli_redirect_denied": true, "cli_no_post_replay": true}
Traceback (most recent call last):
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_machine_ssh.py", line 702, in <module>
    check_websocket_logout(aurl, first_cookie, second_cookie, scope, second_scope, pane, previous['run_id'])
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_machine_ssh.py", line 310, in check_websocket_logout
    assert pane in json.dumps(survivor.state()), 'other owner websocket remains current'
                              ^^^^^^^^^^^^^^^^
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/native_ws.py", line 59, in state
    def state(self):return self.request(1,'state_read')['result']
                           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/native_ws.py", line 57, in request
    event=self.event()
          ^^^^^^^^^^^^
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/native_ws.py", line 37, in event
    opcode,data=self.frame();assert opcode==1
                ^^^^^^^^^^^^
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/native_ws.py", line 30, in frame
    header=self.exact(2);assert header[0]&0x80 and not header[1]&0x80
           ^^^^^^^^^^^^^
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/native_ws.py", line 23, in exact
    part=self.socket.recv(count-len(result));assert part,'unexpected websocket EOF';result+=part
                                                    ^^^^
AssertionError: unexpected websocket EOF
smoke: fail (exit 1)
```

### 共有回線の取消を修正
- スコープの関連25件で、実先頭pollを止めた状態から0バイトの要求のみを閉じ、同じ回線で途切れないsequenceとPing/Pongを確認した。1バイト途中で取り消した場合は物理回収と結果不明を確認した。
- 0バイトのとき回線を閉じる変異と、未送信フレームの番号を誤って消費する変異を別々に加え、build・指定FAILED・元bytes/SHA復元を確認した。記録は `negative/review-r2-writer/`。

### 共有回線の修正後の正式試験
- 製品コミット `17fbc44a0fe733e8ba19f17d5c744ccd73d436ee` を独立作業ツリーでrelease起動した。コア46、bridge 56、machine 132の関連234件を別途確認済み。以前の広い676件は最初の正式試験の記録。
- 実OpenSSHで大きな状態の取得と更新、同じ回線にいる別利用者のWebSocket継続、CLIを確認。初回の失敗と今回の通過は `external-ssh-proxy-r2.log` と `external-ssh-proxy-r3.log` に残した。

```text
smoke: 20261118-native-machine-connections/04-proxy
note: 起動確認は work 全体の性質なので、記録は親 20261118-native-machine-connections に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-ssh
{"cli_receipt_boundaries": 9, "cli_remote_scope_and_input_boundaries": 4, "cli_redirect_denied": true, "cli_no_post_replay": true}
{"scope": "actual A/system OpenSSH/native stdio bridge/actual B; Linux, kernel peer, scoped HTTP and WS", "a_server_processes": 4, "b_server_processes": 1, "native_bridge_processes": 6, "authenticated_links": 6, "actual_cli_management_and_scoped_reads": true, "hostkey_rejection_cases": 1, "actual_hello_and_ping_pong": true, "a_stop_joins_ssh_children": true, "native_restart_preserves_profile_ids": true, "b_pty_run_preserved": true, "private_home_config_keys_known_hosts": true, "actual_management_scope_open": true, "actual_scoped_http": true, "same_uuid_isolated": true, "actual_scoped_ws": true, "actual_large_native_ws_state": true, "logout_other_owner_preserved": true, "foreign_b_realm_input_denied": true, "actual_summary_demand_and_changes": true, "actual_second_uid_process_tested": false}
smoke: pass (exit 0)
```

- 同じrelease成果物から隔離した実SSH試験をさらに2回実行し、どちらも別利用者の継続と大きな状態の配信が成功した。生ログは `review-r2-repeat-ssh.log`。

## 親横断点検からの個別修正

- B から HTTP チャネル開始の確認を受ける前に実 Unix peer を切断し、内部の制御結果が不明でも HTTP DATA は未送信であることと、A の HTTP 応答が `503 machine_unavailable` になることを照合した。送信後は `502 machine_outcome_unknown`。HTTP 入口の関連6件とスコープの関連25件が通過。
- WebSocket の接続世代は URL の固定パスで渡し、REST と同じ現行判定へ通す。Vue の提供ファイルも同時に更新。関連 Vue unit 7件、型検査、配信 JS/CSS の照合、実ブラウザー1件が通過。同じ論理 scope が新しい物理接続で復旧した後、実際の旧接続 ID の upgrade は409になり、新しい接続で端末入力とリサイズが動いた。
- release バイナリでは、実 OpenSSH と Rust A/B、CLI 操作、6つの認証済み接続、B の実 PTY の継続、物理IDの無い WS の400と相違するIDの409を確認。比較用 debug 起動では大きい状態の転送が502になったため、公式 smoke と同じ release を受入証拠にした。
- 負対照は中継前のエラー変換を外すと指定 Rust 試験が失敗。WebSocket のみ物理 ID 照合を迂回した release では実 A/B の同じ負経路が409に代わり101を返し、試験が指定の箇所で失敗した。Rust ソースは SHA-256 `6fb656592513c5d2ffc7ac35f9219f9dc66de85972550a219001bdda507c8114` に復元。ログは `parent-negative-*.log`。

負対照後、コミット `04ba6d3` のreleaseを再ビルドし、実SSH/CLIの共同用途と物理ID不一致の拒否を再度確認した。

## 親最終 R1 からの HTTP 入場修正

現行ルーターの外側でサーバー停止を発行し、ペイン操作より前の共通HTTP入口を通した。接続先への変更は `503 machine_unavailable`、同じ停止中の通常HTTPは `503 unavailable` を返し、同居する現在のAPIの意味を保つ。HTTP machine の関連7件が通過した。中継前503の分類を無効にした実ビルドで指定のケースが失敗し、`http.rs` は SHA-256 `2de4524def4db5fe316146a507f501cc1e8157e8df097bf096c30a0b443c069b` に完全復元した。生出力は `parent-final-admission-negative.log`。
