# 検証記録

## T1 · 接続先の質問登録

- `cargo test --offline --locked -p sodashitsu-server --lib pane_question` は16件成功。実bridgeのTerminalClientと実ペインソケットを使い、質問一覧・本文、別runと重複の拒否、最初の回答、物理切断直後の `no_screen` を検証した。ローカルの取消・期限・再接続も同じ実装で通過した。
- 別worktreeで一覧のrun保持だけを外すと `question list reached transport without its pane gate`、物理peerの保持だけを外すと `the physical peer could close before question transport acceptance` で失敗した。元の実装では同じ検証が成功した。
- 認証の接続観測をゲート経由に戻した負対照は `bridge authentication waited for the question peer gate: Timeout` で失敗した。復元後は接続認証と同期受付を同時に進められた。bridge全体の試験も81件成功した。
- 実WebSocketを使った検証中、バッファ0の `start_send` がbridgeの物理I/Oを直ちに呼び出し、保持中の認証へ再入した。bridge側では有界のフレームを同期受付し、資格の保持を解いてから既存I/Oをflushする。ローカル側のバッファ設定は従来どおり。

## T2 · AのWebSocket中継

- 実A/BのサーバーとUnix bridgeで、2欄各5,000文字の回答をBの元runの質問へ返した。49,409バイトをAの公開WSとBの私有WSで拒否した。各欄の文字数が上限内でも回答オブジェクトが49,153バイトならBが拒否し、その質問を引き続き回答できた。16,385バイトの端末入力と状態取得はAで拒否し、SSHの物理送信の入口に入らないことを観測した。通常のWS制御フレームとアプリケーションpingも通過した。
- 往路で既存の予備確認直後にscopeを失効させ、その後にUnixの実書込みへ入るDataを観測した。復路は同じ失効をブラウザーの同期受付直前に行い、フォームが届かないことを確認した。現在のscopeから同じ保留に有効な回答を1回返した。
- 別worktreeで往路の保持を外すと `a stale answer reached the physical bridge writer`、復路の保持を外すと `unexpected frame` と実フォーム受信、Aの操作別上限を外すと `pane_input entered the SSH write path`、Bの既存回答上限を外すと `invalid_request` の代わりに成功したことで各検証が失敗した。読み取り側だけ書込み期限を外すと `browser.read(&mut input).await` の期限後拒否が失敗した。復元後、接続先ランタイムは169件成功、実行バイナリを別途必要とする既存試験6件は対象外だった。
- Vueの接続先スコープの型も同時に更新した。現行の接続先を開けることを保ち、パーサーとスコープの既存18件およびVueの配布ビルドを確認した。

## T3 · 現在の質問画面

- Vue全体535件と配布ビルドが通過した。ローカルと接続先で同じフォームを受信して回答でき、質問機能のない接続では購読が行われない。物理bindingの更新前にキューへ入った確定通知を無効にし、旧ソケットの更新通知と回答は新しい画面へ持ち越さない。
- 別worktreeでbindingの確認だけを外すと、保留中に接続を替えた回答のPromiseが成功に変わり、回帰試験が失敗した。変更を戻し、ソースのバイト列が一致することを確認した。

## 負対照の生出力

一覧の元runの保持を外した場合

```text
question list reached transport without its pane gate
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 906 filtered out; finished in 0.05s
```

物理peerの保持を外した場合

```text
the physical peer could close before question transport acceptance
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 906 filtered out; finished in 0.03s
```

認証中の接続観測でゲートを取る場合

```text
bridge authentication waited for the question peer gate: Timeout
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 907 filtered out; finished in 1.07s
```

往路の物理書込みで資格の保持を外した場合

```text
assertion `left == right` failed: a stale answer reached the physical bridge writer
  left: 2
 right: 1
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 909 filtered out; finished in 0.07s
```

復路の同期受付で資格の保持を外した場合

```text
unexpected frame: Some(Ok(Text(Utf8Bytes(b"{\"id\":4,\"result\":{\"form\":{\"questions\":[{\"id\":\"draft\",\"label\":\"Draft\",\"required\":true,\"type\":\"edit\"},{\"id\":\"notes\",\"label\":\"Notes\",\"required\":true,\"type\":\"edit\"}],\"title\":\"From B\"},\"question\":{\"id\":\"7833f91d-08bd-474d-93bd-4224ee4e7a3e\",\"origin\":{\"pane_id\":\"8012b8e4-2b9c-459b-a079-fe538c2f7575\",\"pane_label\":null,\"run_id\":\"b5e39f4c-e861-4f7f-98fa-57ff6f3f2e24\",\"tab_id\":\"4c5fda79-1b86-4560-a8bd-02b07318ec92\",\"tab_label\":\"\",\"workspace_id\":\"c5a79622-8178-4d2c-b389-67ed22d72d22\",\"workspace_label\":\"\"}}}}"))))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 909 filtered out; finished in 0.09s
```

Aの操作別の上限を外した場合

```text
pane_input entered the SSH write path
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 909 filtered out; finished in 0.09s
```

Bの回答オブジェクト上限を外した場合

```text
assertion `left == right` failed
  left: Null
 right: "invalid_request"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 909 filtered out; finished in 0.09s
```

ブラウザー受信側で書込み期限を外した場合

```text
assertion failed: matches!(browser.read(&mut input).await, Err(Error::Unavailable))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 910 filtered out; finished in 0.06s
```

Vueで物理bindingの照合を外した場合

```text
AssertionError: promise resolved "undefined" instead of rejecting

 Test Files  1 failed (1)
```

## T4 · ブラウザー試験の調整

初回は二つの画面の質問の分離と有効な回答の結果まで通った。復帰先を確認するとき、試験は質問が開く前の端末フォーカスを設定していなかった。画面上で端末にフォーカスしたことを確認してから質問を送るようにした。

```text
Error: expect(locator).toBeFocused() failed

Locator:  locator('.pane-surface[data-active=true]').getByLabel('端末への入力', { exact: true })
Expected: focused
Received: inactive
Timeout:  8000ms
```

修正後はLinuxの隔離releaseバイナリ `ae722f68`、実OpenSSH、実CLI、Chromiumで34.5秒、1件成功。AとBの固有の質問、30KiBの回答、端末入力への混入なし、確定前の実SSH切断から同じ保留へ回答、確定応答だけを失った後の旧ID拒否、取消と期限、BのCLI切断、Bの画面からAへ戻ったあとの `no_screen`、元ペイン停止時の保留消失を観測した。

横断点検後のChromium試験は47.6秒、1件成功。実ブラウザーの一覧・本文・発信元を質問IDとrunで照合し、Aで片方だけログアウトしたときのBの旧画面消失、旧Cookieでの401、別のA画面の継続、新しい接続での同じBの保留とCLI回答を確認した。元ペインの停止で呼出元のプロセスも消える場合があるため、実ペインと別に生き残るBの認証済み `pane.sock` を追加試験し、実ソケットから `{"status":"cancelled","reason":"pane_ended"}` を一行受信した。質問関連Rust試験19件とVue型検査が成功した。

## 配布版の全試験で見つかった既存試験の競合

隔離した `9b60339c` では、接続先ブラウザー6件とローカル質問ブラウザー7件を通過した後、全Rust試験のうち子プロセスの終了を `/proc` で読む既存試験が一度失敗した。対象となる `runtime/project_exec` と `crates/pty` は今回の変更前後で一致している。単独再実行は成功した。子を起こして `/proc/<pid>/stat` を開き、子を終了してから読み取る別試行では `ESRCH` を再現した。現行Rustではこのerrnoは `ErrorKind::Uncategorized` になる。

```text
thread 'runtime::project_exec::broker::tests::normal_exit_stops_same_group_pipe_holder_and_reuses_slot' (197428) panicked at crates/server/src/runtime/project_exec/broker/tests.rs:324:21:
assertion `left == right` failed
  left: Uncategorized
 right: NotFound

test result: FAILED. 902 passed; 1 failed; 8 ignored; 0 measured; 0 filtered out; finished in 214.10s
smoke: fail (exit 101, 3 本)
```

```text
procfs read after exit: errno=3 name=ESRCH No such process
kind=Uncategorized errno=Some(3) previous=false fixed=true
```

消失を示す `ENOENT` と `ESRCH` の両方を認めるよう、試験の `/proc` の判定を修正した。親プロセスのreap、後続プロセスの停止、次の実行枠の検証は現在も同じ試験で行う。

## 受け入れ基準ごとの結果

- AC1 合格。AとBの独立画面で、各ブラウザーの一覧、本文、発信元、実CLIの応答を照合した。約30KiBが届き、各WSと回答の上限超過を拒否し、回答内容が端末入力や表示に混ざらなかった。
- AC2 合格。Aから実SSHを切って復旧し、元の保留へ有効な回答を返した。Aの片方の資格を失効して、旧画面の終了と401、別画面の継続、再ログイン後の同じ質問を確認した。確定後の応答喪失、旧IDとrun、再送と重複の拒否も実接続で確認した。
- AC3 合格。Bの選択の前後、最後のB画面の離脱、CLI切断、期限、画面取消、元PTY終了を確認した。元runが終わった後に読み取りを継続できる認証済みUnix接続で、結果の `pane_ended` を確認した。通常端末とローカル質問の実ブラウザー試験も通過した。

## 起動確認

隔離worktreeの `35acf5ce` で `aidev smoke` を実行した。Rust release全サーバー試験とHTTP/WS統合、配布CLI、実SSHとChromiumを使用した。配布済みのJS/CSSはブラウザーが取得したバイト列と一致した。先の `9b60339c` では接続先スモークのChromium6件、通常質問のChromium7件、Vue全535件も通過している。最終候補で追加した試験はRust全試験とSSHのブラウザー試験に含めた。

```text
test result: ok. 904 passed; 0 failed; 8 ignored; 0 measured; 0 filtered out; finished in 213.57s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
  1 passed (37.0s)
smoke: pass (exit 0, 5 本)
```

## 未検証の範囲

- 本作業の実環境試験は隔離Linux。サーバーの既存ignored試験8件は、別途のCLIバイナリ指定などを伴う試験で今回の範囲外。サーバーとmachinesのClippyは完走し、既存箇所の警告が残った。

## T6 · 実SSHでの上限と保留したままの画面切替

上限超過の二つの実RPCも送信フレームに含まれるため、初回の確認ではVueが送った有効回答の件数と混在した。試験が送る照合用IDを区別し、有効な画面操作だけの件数を数えた。

```text
Error: expect(received).toHaveLength(expected)

Expected length: 1
Received length: 3
Received array:  [{"id": 4000000002, "method": "question_respond", "params": [Object]}, {"id": 4000000003, "method": "question_respond", "params": [Object]}, {"id": 6, "method": "question_respond", "params": [Object]}]
```

Chromiumで、実SSHを通した49,153バイトの回答と10,001文字の欄がBで拒否され、49,409バイトのRPCと16,385バイトの端末入力・通常RPCではAの実WebSocketが閉じることを確認した。保留していた元のBのフォームとCLIには、後から送った約30KiBの有効回答だけが届いた。Bの質問を閉じて保留した状態からAへ移ると旧WSが閉じ、Bを再選択した画面は同じ質問IDとrunを受信して一回回答した。この実ブラウザー試験は38.3秒で成功した。

`9502ad4e` の隔離worktreeで型検査、実SSHのブラウザー試験、資産確認を再実行した。`35acf5ce` との差分はブラウザー試験とaidev記録で、両バイナリと配布Vueのソースは一致した。全サーバー試験は冒頭の配布版結果を使った。

```text
  1 passed (39.9s)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && git diff --exit-code -- web/dist/assets
smoke: pass (exit 0, 3 本)
```
