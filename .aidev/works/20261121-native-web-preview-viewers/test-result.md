# テスト結果 · 開発Webアプリの表示先

## 実行結果

- Linuxの隔離サーバー2台の実OpenSSHを使用。配布用にビルドしたVueを埋め込んだ開発ビルドで、実Chromiumの機器切替と実PTYからのCLI一覧を1件の結合試験で確認した。
- Rustの表示許可と候補管理の関連14件、Vueのクライアント試験80件が成功。
- 隔離サーバーの2つの実PTYで、操作対象のID、別の実行の空一覧、余分な `--pane` の終了コード2、解除後の空一覧を確認した。

## 受入基準

- AC1: pass。同じChromiumの2画面で別の表示先IDを取得した。時刻を30秒進めて画面と実CLIで同一IDの更新を照合した。別画面の明示取消で、そのIDだけが消えた。元WSで許可を取り消した状態で次の自動更新を行い、サーバーの `preview_not_found` が画面へ出たことと再登録されないことを確認した。90秒の期限境界はRustで時刻を制御した。
- AC1: pass。パネルを閉じた後に保留していた実WS登録を通すと、同じ画面の解除が後に届き、実PTYの一覧が空になった。閉じた後に時計を65秒進めても送信がない。実際に確定済みの許可の返信をChromiumまで届けずに5秒の期限を進めると、元WSと画面が失効して実PTYの一覧は空、新WSに再登録は発生しなかった。
- AC2: pass。同じrunに入った2つのID、別の実ペインの空一覧、旧run・他のWSの期待IDの拒否を確認した。端末を停止して同じペインを起動すると、画面の許可は閉じて、新runで一覧は空。32件の枠・更新の同一IDと期限は単体試験で確認した。
- AC3: pass。別のタブのAと選択先Bの実PTYでそれぞれ自分のIDだけを取得した。実OpenSSHを物理切断し、Bの元WSと画面の終了、再許可前のBの空一覧、Aでの旧scopeのupgrade拒否を観測した。新scopeで明示許可するとBに別のIDが出て、Aの画面と実CLIのIDは同じだった。

## 対照試験

解除の曖昧な競合を受理済みとして扱う処理と、閉じた画面の送信待ち更新を止める修正を入れる前の出力。

```text
FAIL  tests/client.test.ts > preview viewer permissions on the original socket > retires its exact connection when a changed response leaves removal uncertain
AssertionError: expected false to be true // Object.is equality

- Expected
+ Received

- true
+ false

FAIL  tests/client.test.ts > preview viewer permissions on the original socket > drops a queued renewal for a closed view and still sends its release
AssertionError: expected [ 'preview_watch', …(2) ] to deeply equal [ 'preview_watch', 'preview_unwatch' ]

- Expected
+ Received

  [
    "preview_watch",
+   "preview_watch",
    "preview_unwatch",
  ]
```

修正後は、確定できない解除で元WSを閉じ、別接続に再送しない。送信待ちから閉じた画面の更新だけを落とし、解除を送信する。回帰2件はいずれも成功。

## 既存の質問画面の試験

`--machine-web` のうち、既存の実OpenSSH質問画面の試験は、Aへ切り替えた後にBのfixtureが `screen-closed` を書くのを待ってタイムアウトした。候補 `e9b0e07d` の製品で2回（全該当試験で1回、同一製品の単独再試験で1回）、表示許可の実装前 `03c03591` の独立releaseで2回実行し、いずれも同じ行で失敗した。表示許可の結合試験、機器切替後の通常端末入力、今回の修正ケースは成功した。

```text
Error: expect(received).toBe(expected) // Object.is equality

Expected: true
Received: false

Call Log:
- Timeout 8000ms exceeded while waiting on the predicate
```

## 隔離配布版

- 最新の確定コミット `998a7ed8` を作業フォルダー外のLinux worktreeでビルドした。Rustはプロトコル79、サーバー単体1010、引数1、ペイン6、ランタイム7、連続端末9の1112件が成功。サーバー単体のignore14件のうち、候補管理の隔離OpenSSH用fixtureは起動確認で明示実行した。
- Vueクライアント80件、実Chromiumの表示許可と選択機器の通常端末入力2件が成功。候補 `e9b0e07d` で確認した機器・操作クライアントの137件は、差分が試験と記録だけであることを照合した。最新版の件数と重ねて数えない。
- 既存の候補操作と再起動、実PTYの資格とCLI、ブリッジ起動を再検証。隔離worktreeは起動確認の終了時に差分なし。

```text
ok preview OpenSSH: separate A/B candidates, no app connection, both physical cut phases
ok preview restart: previous run and candidate refused, fresh registration accepted
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
smoke: pass (exit 0, 10 本)
```

この工程で受け入れた範囲は表示先の許可、解除と期限、通常WSおよび選択機器のSSH、生きているペインからの表示先確認。ブラウザーPCのヘルパーと開発アプリの接続・URL・転送は後続。

## 認証失効の対照試験

2つの通常ログインそれぞれの表示先を同じ実ペインに登録した。片方をログアウトし、実際の認証保存を同期点で止め、別に有効なペイン内資格で一覧を読む。修正前は保存中の一覧に古いIDが含まれた。

```text
assertion `left == right` failed
  left: Object {"viewers": Array [Object {"id": String("0e12a222-cc34-42f7-97b2-7289c47b7a11")}, Object {"id": String("39143a70-a6f8-4bac-afca-1c2424ab15cc")}]}
 right: Object {"viewers": Array [Object {"id": String("0e12a222-cc34-42f7-97b2-7289c47b7a11")}]}
```

修正後は、認証保存中と完了後のどちらも有効な一方のIDだけを返した。通常とBの物理中継を含むプレビューの関連15件が成功。

確定コミット `07755b4a` の隔離配布版でも、同じRust試験15件、実Chromium・OpenSSHの表示許可1件、候補管理とブリッジの起動確認が成功。起動確認は6本すべて成功し、隔離worktreeに差分はなかった。
