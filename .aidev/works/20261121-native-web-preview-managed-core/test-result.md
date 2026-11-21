# テスト結果 · 手動・自動で共有するRustプレビューヘルパー

## 検証条件

別worktreeを `191d3a862ae37de7a131208db94df854f45a17c6` に固定してLinuxのreleaseを起動した。Chromiumは実ブラウザー、AからBへの中継は実OpenSSHを使用した。独立Rust呼出し元の統合試験は、管理役を差し替え、ブラウザー役とアプリに実TCPを使った。

## 受け入れ基準

- AC1 合格。実Chromiumが手動CLIで認可し、POST、先行SSE、テキストとバイナリーのWSを通した。Bの一つの表示を撤回して23接続を閉じ、同じヘルパーのB2が継続した。物理OpenSSHを切断した後もAの既存アプリWSとPTYが続いた。配布Vueの認可拒否、取消、非表示、B切断後のA継続も確認した。
- AC2 合格。公開Rust入口の独立試験4件が通った。誤ったUUIDと割当て待ちの停止でReady・準備RPCを発行しない。現行割当てはGatewayを通して実上流のSSEを受ける。呼出し元停止と管理経路切断を別々に起こし、ブラウザー接続と上流にEOF、待受へ再接続拒否、`run` の終了をそれぞれ観測した。
- AC3 合格。管理クライアント4件、ヘルパー29件、配布CLI65件で既存の境界を確認した。実TCPとWebSocketで期限前の未送出、確定容量拒否の有限な再試行、応答喪失時の書込み1件を観測した。負対照は [独立点検](review.md) に記録した。
- AC4 合格。外部worktreeの `./scripts/smoke --preview-helper-core` で共有・独立Rust呼出し・CLI・実Chromium/OpenSSHを実行した。プロトコル24件、サーバープレビュー69件、機器WS8件も通った。機器WSのうち3件はプレビューの絞り込みと重複する。起動確認5本はすべて成功した。

## 失敗の証跡

この受け入れラウンドでは失敗が発生していない。

## 起動確認

```text
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --preview-helper-core

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 29 tests
.............................
test result: ok. 29 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.49s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.66s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 24 tests
........................
test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s


running 65 tests
.................................................................
test result: ok. 65 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s


running 70 tests
..................i...................................................
test result: ok. 69 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 5.08s

preview gateway smoke: Chromium authorization, POST, SSE, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && python3 scripts/smoke_web_preview_gateway.py target/release/soda target/release/sodactl --vue
preview Vue smoke: bound DOM and WS, denied loopback, abort, hidden view keeps its socket until revoked, real B SSH cut leaves browser A and its PTY live
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-server --lib runtime::machines::proxy::websocket -- --test-threads=4

running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1077 filtered out; finished in 0.43s

$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 5 本)
```

## 検証範囲

- 通常のサーバープレビュー試験では専用の実SSH計測用バックエンド1件がignoreになった。このバックエンドの送出保留の検証は先行の [ペインCLI](../20261121-native-web-preview-pane-open/test-result.md) で実行済み。今回は実配布サーバーと実SSHの両方を起動した。
- 操作元サービスの自動起動とブラウザーPCの証明は後続の対象。今回のRust呼出し元は試験から起動した。
- 追加した `--preview-helper-core` は開発用スモークの入口。対象の起動確認5本は隔離した設定で実行し、普段の設定は復元した。

## 最終候補の再検証

レビューR1で見つかったReadyとActiveの競合を修正した `0571e32ea5c3d51c25bd373b1d38ee94e2443138` で、同じ外部worktreeとreleaseの検証を実行した。ヘルパーの単体32件、直接呼出しの統合4件を含むRust試験206実行と、実Chromium・OpenSSHの2シナリオが成功した。Rust試験のうち3件は2回実行された。専用の実SSH計測用バックエンド1件は通常試験でignore。新しい回帰試験3件の負対照を [独立点検](review.md) に記録した。修正後の受け入れラウンドで失敗は発生しなかった。

```text
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --preview-helper-core

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 32 tests
................................
test result: ok. 32 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.51s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.66s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 24 tests
........................
test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s


running 65 tests
.................................................................
test result: ok. 65 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s


running 70 tests
..................i...................................................
test result: ok. 69 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 5.05s

preview gateway smoke: Chromium authorization, POST, SSE, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && python3 scripts/smoke_web_preview_gateway.py target/release/soda target/release/sodactl --vue
preview Vue smoke: bound DOM and WS, denied loopback, abort, hidden view keeps its socket until revoked, real B SSH cut leaves browser A and its PTY live
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-server --lib runtime::machines::proxy::websocket -- --test-threads=4

running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1077 filtered out; finished in 0.43s

$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 5 本)
```
