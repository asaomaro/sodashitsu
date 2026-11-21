# テスト結果 · 許可済みWebプレビューのアプリWebSocket

## 実行したもの

- `cargo test --locked --offline -p sodashitsu-protocol --features json web_preview` · 20件通過。
- `cargo test --locked --offline -p sodashitsu-server --lib preview_ -- --test-threads=4` · 最終コードでローカルのプレビュー58件が通過。
- 配布用コミット `a5755a44` の別作業ツリー。プレビュープロトコル20件、サーバー58件、機器WS8件（3件重複、Rust計83件）、Vue 80件と起動確認6本が通過。
- 先行コミット `ae3b551c` のサーバー全単体試験は1,059件通過。独立隔離専用など既定の14件は除外。
- 最終コミットのサーバー全単体試験は1,059件通過、1件失敗、既定の14件を除外。失敗した既存のアプリ設定試験は同じバイナリで単独再実行を2回行い、両方通過した。アプリ設定の全11件も2回とも通過した。

## 受け入れ基準ごとの判定

- AC1 · 実PTYのCLIから登録したアップグレード先へ `/hmr?fixture=1` を送り、Host、`X-Preview-Test`、提示 `first, selected` と選択 `selected` をアプリと制御WSの両方で照合した。日本語テキストとバイナリーが同じ種別で往復した。提示外の選択、未要求の圧縮、管理ポート、余分なホスト、二重スラッシュ、別WS、旧IDを拒否した。
- AC2 · 256KiBは1メッセージで往復し、要求側とアプリ側の1バイト超は拒否した。空の受信件数と、最大長で受信バイト枠が埋まった際の再開を確認した。HTTPとアプリWSを同じ登録枠に入れ、実接続の24/25・64/65、取消でのTCP EOFと枠再利用、共有操作64/65、別メソッドの継続を観測した。アプリWSの実制御による無操作の直前・等号を確認し、別WSから拒否された読取りで期限が変わらず、正しい待機読取りと送信が完了した書込みの両方で期限が更新されることを確認した。
- AC3 · Bの実アプリからのデータを、特定ヘルパーWSへの最初の物理書込み前に止めた。実OpenSSHを切り、旧WSに応答が届かず上流も閉じた。新scopeから記録済みの旧準備ID・ストリームIDが拒否され、Bの新しい転送が成功した。Aは受理前、元依頼を閉じた直後、Bを切断した後の3回に同じアプリストリームで異なるデータを観測した。同じペイン・run・端末から切断前後にそれぞれ異なる出力を得た。

## 失敗の証跡

書込みの取消を未読の通常終端に戻した負の対照。64件の実枠を埋め、TCPの書込みを止めた状態で機器を切らずに当該書込みだけを取り消した。ソケットは閉じたが、枠が戻らず失敗した。

```text
$ cargo test --locked --offline -p sodashitsu-server --lib preview_app_socket_and_http_share_the_actual_owner_and_global_slots -- --test-threads=2
interrupted physical write retained its shared slot: Elapsed(())
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1071 filtered out; finished in 3.28s
```

取消が受信側の終了と競合した場合も、実I/Oの終了後に枠を返す。アプリが先に正常Closeした場合は保留中の書込みを失敗にしてソケットを閉じ、受信済みデータ・終端を通常の読み取りで返す。修正前は正常Closeも同じ中断と扱い、次の試験に失敗した。

```text
$ cargo test --locked --offline -p sodashitsu-server --lib preview_app_socket_orderly_close -- --test-threads=2
called `Result::unwrap()` on an `Err` value: NotFound
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1073 filtered out; finished in 0.25s
```

上流が過大メッセージを送り切れない場合、OSがEOF以外に接続リセットを返すことも隔離採取で観測した。受信された追加フレームがないことは両方で検証した。

最終コードの全単体試験で、既存のアプリ設定試験が要求を作る時点で一度失敗した。対象のアプリ設定と型検査は今回の差分に含まれない。同じバイナリで単独2回を行い、両回通過した。

```text
$ sodashitsu_server-7812f4c7a6863fc2 --test-threads=4
test runtime::apps::control::tests::actual_hub_creates_moves_removes_views_sets_project_and_closes_apps_without_pty ... FAILED
called `Result::unwrap()` on an `Err` value: Invalid
test result: FAILED. 1059 passed; 1 failed; 14 ignored; 0 measured; 0 filtered out; finished in 266.09s
$ sodashitsu_server-7812f4c7a6863fc2 actual_hub_creates_moves_removes_views_sets_project_and_closes_apps_without_pty --test-threads=1
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1073 filtered out; finished in 2.03s
```

## 起動確認

`a5755a44` の別作業ツリーを固定し、実OpenSSHのアプリWSとHTTP、候補操作の回帰・再起動、既存の機器WebSocketとVueのテスト、追跡ファイルの整合を確認した。実行に用いた設定は終了時に復元した。

```text
$ aidev smoke 20261121-native-web-preview-app-ws
HEAD is now at a5755a44 fix(preview): preserve buffered application messages after orderly close
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.00s
test result: ok. 58 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 3.85s
ok app WebSocket OpenSSH: negotiated subprotocol, 256KiB echo, no old data, A stream and PTY survive
ok preview HTTP idle: 25ms helper polling survives but a silent upstream closes
ok preview HTTP OpenSSH: maximum write, old body quarantined, old IDs rejected, A stream and PTY survive
ok preview OpenSSH: separate A/B candidates, no app connection, both physical cut phases
ok preview restart: previous run and candidate refused, fresh registration accepted
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1066 filtered out; finished in 0.44s
      Tests  80 passed (80)
smoke: pass (exit 0, 6 本)
```

期限試験を補った `63ea0f9a` も別作業ツリーへ固定し、リリース設定で焦点試験を再実行した。製品コードの唯一の差分は `#[cfg(test)]` の検査用アクセサで、これを除くと配布用コミットと同じ内容である。

```text
$ aidev smoke 20261121-native-web-preview-app-ws
HEAD is now at 63ea0f9a test(preview): verify application socket idle renewal and rejection boundaries
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1073 filtered out; finished in 0.24s
smoke: pass (exit 0, 3 本)
```

## 未検証の穴

ブラウザーPCのゲートウェイでのチケット・Cookie、ブラウザーとアプリのHTTP／WS結線、手動ヘルパーの統合とVueからの起動は後続。性能・他OSの受け入れは上位計画で扱う。
