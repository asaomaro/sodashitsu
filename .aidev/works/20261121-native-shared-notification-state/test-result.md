# テスト結果 · 通知の先送りと対応済み

## 対照試験

同じ実PTY上の待機について、担当前確認での拒否では元IDを保持し、その後の追跡付き入力で本文とEnterの書き込みが成立してから一覧を確認した。修正前は、その時点でも通知が現行だった。

```text
assertion `left == right` failed
  left: Some(Notice { notice_id: 6c547419-c843-4306-a1a4-90803182a0e1, kind: Waiting })
 right: None
```

修正後は書込み前の拒否では元IDを維持し、実入力後の現行通知は空になった。元の実行を終了する前に待機状態を確認し、再起動したペインで旧IDが使えないことを確認した。

WebSocketの終了を、書き手がキューから取り出した後とHubの受理前の間で止めた。元WSの通常の取消通知はテストで意図的に保留した。元WSの終了処理を受理ガードに伝える前は、終了済みの要求を保存した。

```text
assertion `left == right` failed
  left: Object {"notices": Array [Object {"at": Number(1795272170354), "kind": String("waiting"), "notice_id": String("ab85ee22-15f4-4619-b08b-f677c74e3c64"), "pane_id": String("723700eb-5724-47a9-8709-17cd01fbe028"), "run_id": String("04b32944-b173-48eb-b3ea-36a0e72459a6"), "status": String("deferred"), "workspace_id": String("85f8cc88-4f37-408b-9534-fc0456092e31")}], "revision": String("1")}
 right: Object {"notices": Array [], "revision": String("0")}
```

取得応答をエンコードした後、元runを継続したまま通常入力を受け付けて別の待機を報告した。通知世代の送信時照合を追加する前は、旧IDの成功応答が届いた。

```text
assertion `left == right` failed: {"id":2,"result":{"notice":{"kind":"waiting","notice_id":"f6877dcf-12f8-4e1d-9d61-d617ed3e281e"}}}
  left: Null
 right: Object {"code": String("notification_changed")}
```

修正後は通知の未発行状態と異なる待機のどちらも、旧世代の成功応答を送る前に拒否した。置換前の失敗では操作元に `persistence_failed` を返し、確定済みの時刻・版・ファイルを維持した。実ファイル置換後のエラーでは、操作元にも購読側にも成功を送らずに接続を閉じ、再起動後に置換済みの記録を一件読み込んだ。

## 受け入れ基準の観測

- AC1 · 実PTYのClaude Codeフック形式を配布CLIの通知報告に渡す。二本の通常ログインWSで同じID、同じ状態の再報告でも同じID。別の実PTY、異なる会話の報告、見つからない通知、旧run、失効資格を拒否。通常入力と追跡付き実入力の後に空、新しい待機は新ID。
- AC2 · 先送りの確定時刻は別の接続の取得と購読で同じ。対応済みを先に確定し、後着の先送りでも状態を維持。書き手の受理前に元WSを閉じても保存されず、受理後の終了では別の接続・ファイルが旧IDの確定を一件だけ示した。再接続後は最新確定版を取得した。
- AC3 · 512件と513件目、時計の戻り、両判断の7日ちょうどの境界を検証。実際のサーバーを同じstateで起動し直した後も確定判断を読める。旧runの更新を拒否し、新runの通知IDには旧記録を適用しない。

## 固定コミットの外部 worktree での配布版検証

`9af1d33a` の外部 worktree で release バイナリをビルドし、`aidev smoke` の8コマンドを実行した。整形、通知プロトコル6件、通知のサーバー試験6件、実PTYと別々にログインした2接続での共有・再起動、予約のプロトコル24件とサーバー24件、プレビュー15件、実PTYのCLI認証、実ブリッジが成功した。プレビューのフィクスチャ専用試験1件は通常のフィルター実行では対象外。外部 worktree に差分は出なかった。

同じ外部 worktree で `cargo test --release --locked -p sodashitsu-server --lib actual_prompt_ -- --test-threads=4` を単独で実行し、`actual_prompt_pane_accepts_only_the_current_waiting_observation` が成功した。追跡付き入力の書き込み前拒否で通知IDを維持し、実PTYへの書き込み成立で解除することを確認した。通常の入力は配布版の通知スモークでも確認した。Rustの合計は76件。実行記録は `/tmp/soda-native-notifications-exact-9af1d33a.log`。

## 最終レビューの差し戻し · WSの異常終了

実WSから不正JSONを送る。Hub受付前の更新と、WSのClose送信前の終了処理をゲートで止める。先に終了処理まで進めた後にHubの試行を解放し、別WSから確定状態を読む。修正前は通常Closeを通過した直後、不正JSON経路で下記のとおり失敗した。

```text
running 1 test
test runtime::panes::hub::topology::tests::reports::notification_ws::notification_ws_distinguishes_close_before_and_after_pane_admission ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::notification_ws::notification_ws_distinguishes_close_before_and_after_pane_admission stdout ----

thread 'runtime::panes::hub::topology::tests::reports::notification_ws::notification_ws_distinguishes_close_before_and_after_pane_admission' (3382909) panicked at crates/server/src/runtime/panes/tests/notification_ws.rs:178:9:
assertion `left == right` failed: malformed request: true
  left: Object {"notices": Array [Object {"at": Number(1795273449974), "kind": String("waiting"), "notice_id": String("d20542c1-1a7e-4769-aeba-79975a858e7e"), "pane_id": String("b20e56aa-cae6-4969-b71f-f0fa4ed69a9f"), "run_id": String("9339c36b-47f0-481d-9abc-55915a6732f8"), "status": String("deferred"), "workspace_id": String("56c27474-139b-4f53-9388-5ee1c140a4c7")}], "revision": String("1")}
 right: Object {"notices": Array [], "revision": String("0")}
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::notification_ws::notification_ws_distinguishes_close_before_and_after_pane_admission

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1030 filtered out; finished in 0.23s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

共通終了でpendingを閉じる修正後、`cargo test --offline --locked -p sodashitsu-server --lib notification_ -- --test-threads=4` は10件成功。実WSでは両方の受理前の終了で更新や配信が起こらず、受理後は元通知だけが保存され配信された。詳細ログは `/tmp/soda-native-notifications-final-positive.log`。

修正コミット `640e5022` の外部worktreeから配布版を再ビルドし、同じ8コマンドとRust76件が成功した。通常・異常終了を合わせた回帰試験、追跡付き実PTY入力、二つの認証済み接続、再起動後の共有判断、予約・プレビュー・実ブリッジを再確認した。外部worktreeは差分なし。実行記録は `/tmp/soda-native-notifications-exact-640e5022.log`。
