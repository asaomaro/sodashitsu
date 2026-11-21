# 検証 · Webプレビューの手動ヘルパー

## T1 · 要求の形とOriginの入口

プロトコルの `web_preview` 5件が成功した。指定ID以外の欄、Originやポート、nil UUID、合わない2個のIDを拒否した。Aの固定ルートへ中継するupgradeは、許可リスト外、重複および内部ヘッダーだけの公開要求でB向けのOriginを付けない。現行AのOriginだけをBの固定Hostとは別に保持する。Bの実Unix peerを使うmiddlewareの隔離入口で取得した内部型と元ヘッダーの除去を確認し、経路外、不正Origin、閉じたpeerの要求は拒否された。3件を含むRustサーバーのプレビュー関連20件が成功し、OpenSSHフィクスチャ用の1件は通常のフィルター実行から除外された。ログは `/tmp/soda-native-preview-helper-t1-protocol.log` と `/tmp/soda-native-preview-helper-t1-r2d.log`。

## T2 · 現在の表示許可とヘルパーの同時所有

既存のアプリ設定操作から同じworkspaceのプロジェクトを変更する。実WSの同じrunと表示先を更新した後も古いscopeを保持する実装では、CLI側の再登録が次のように失敗した。

```text
running 1 test
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_helper_refreshes_the_viewers_scope_after_a_same_run_project_edit ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_helper_refreshes_the_viewers_scope_after_a_same_run_project_edit stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_helper_refreshes_the_viewers_scope_after_a_same_run_project_edit' (3433112) panicked at crates/server/src/runtime/panes/tests/preview_helper_ws.rs:132:5:
assertion `left == right` failed: {"error":{"code":"preview_changed"},"id":3}
  left: Null
 right: Object {"helper_id": String("89425b1c-595d-46e0-9265-af72804ac2ec"), "origin": String("http://127.0.0.1:45343"), "target": Object {"pane_id": String("837486fa-dd1c-4458-8506-a6eb4e90d66c"), "run_id": String("255d68d2-fb4f-4bac-95d8-869e75e1aa5f"), "workspace_id": String("c077a731-5b87-4f6d-b64f-bb5cebf36e1c")}, "viewer_id": String("9625fd31-6312-497f-844f-e42f08b7f3d4")}
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_helper_refreshes_the_viewers_scope_after_a_same_run_project_edit

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1037 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`

```

画面の更新前、ヘルパーが同じIDを使って更新する競合を独立再レビューで追加した。最初の修正だけでは、実runが同一でも認証されたヘルパーの更新が失敗した。

```text
running 1 test
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_helper_renews_before_a_browser_refresh_after_a_same_run_project_edit ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_helper_renews_before_a_browser_refresh_after_a_same_run_project_edit stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_helper_renews_before_a_browser_refresh_after_a_same_run_project_edit' (3438861) panicked at crates/server/src/runtime/panes/tests/preview_helper_ws.rs:127:5:
assertion `left == right` failed: {"error":{"code":"preview_changed"},"id":2}
  left: Null
 right: Object {"helper_id": String("8d6354c4-b0fd-44a4-9532-a0ef48f74911"), "viewer_id": String("bc877f60-0f3a-4420-a358-108b310bd445")}
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_helper_renews_before_a_browser_refresh_after_a_same_run_project_edit

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1038 filtered out; finished in 0.07s

error: test failed, to rerun pass `-p sodashitsu-server --lib`

```

両修正後にRustの `preview_` 22件が成功した。別ログインで接続したヘルパーは、同じrunの設定変更後に画面を更新する前でも同じIDを更新できた。既存の通常WSの終了、候補、表示先、ブリッジも再確認した。ヘルパーの物理muxの追加試験はT3に置く。ログは `/tmp/soda-native-preview-helper-t2-r2-positive.log`。

## T3 · 現在の割当と実WSの送出

Rustの `preview_` 25件が成功した。二つのB realmを実Unix muxの同じ物理peerで使い、別の物理peerは同じ管理Originでも対象表示先を取得できない。Bで確定した更新を別WSで観測した後に物理書き込みを止め、回線終了後に旧応答が送られず、別peerの表示先を保持することを確認した。通常のWSでは、表示元の取消・異常終了・保存待ち中の認証失効とヘルパー自身の正常終了を観測した。Vueのクライアント試験80件とビルドが成功し、操作パネルに更新時点の接続状態を返せる。Rustログは `/tmp/soda-native-preview-helper-t3-r2.log`。

## T4 · 配布CLIの管理WSと応答の検証

正しい登録IDに不正なOriginを含む成功フレームを実TCP WebSocketで返した。実authority検査の追加前は次のように失敗した。

```text
running 1 test
test web_preview::helper::tests::helper_rejects_malformed_origin_authority_before_emitting_ready ... FAILED

failures:

---- web_preview::helper::tests::helper_rejects_malformed_origin_authority_before_emitting_ready stdout ----

thread 'web_preview::helper::tests::helper_rejects_malformed_origin_authority_before_emitting_ready' (3483703) panicked at crates/sodactl/src/web_preview/helper.rs:245:13:
ready was emitted for https://[not-ip]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    web_preview::helper::tests::helper_rejects_malformed_origin_authority_before_emitting_ready

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 67 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sodactl --bin sodactl`

```

修正後のCLI試験68件が成功した。不正IPv6と不正な形式・範囲のポートを拒否してready行を出さない。初回の応答喪失で0件、更新拒否では最初のready行1件だけ、再送なし。管理WSを共有する既存のhandoffも同じ試験群で成功した。ログは `/tmp/soda-native-preview-helper-t4-r2.log`。

## T5 · 実Chromium・配布CLI・物理OpenSSH

隔離した両機器と実PTY、配布モードの `soda` と `sodactl`、実Chromiumを使用した。ChromiumのDevToolsでWebSocket upgrade時のOriginを観測し、別ログインで起動したCLIの応答とA/Bそれぞれで照合した。Bの内部HTTPのURLはAのOriginと異なる。CLIなし・接続中・SIGTERM後の未接続を画面から確認した。認証失敗、Aの表示先をBで指定、二重接続はready行無し。SIGTERMでは成功行を追加せずstderrも空で終了0だった。

B側の成功をエンコードした時点で一時停止し、別のブラウザーWSから接続済みを読んで確定を確認した。物理muxの送出で停止して実SSHを終了させた。CLIは終了1でready無し、旧scopeのupgradeと新scopeからの旧表示先・旧ヘルパーIDの利用を拒否した。新しい表示先とヘルパーは別ID、Aの両IDは維持。A/Bに登録した監視アプリへの接続は0件。既存の表示許可のChromium試験も成功した。ログは `/tmp/soda-native-preview-helper-chromium-r2.log` と `/tmp/soda-native-preview-helper-release-development.log`。初回のfixture起動でPythonのモジュール名とローカル変数が同名だったため、試験内の変数を改名し、同じ配布版で実行して成功した。

全体点検で、切断した要求が実際に割り当てたIDも照合するようにした。送出直前の成功エンベロープをテスト用ゲートで開き、まだCLIへ届いていない実IDを取得する。そのIDで新scopeからの更新を試し、次のヘルパーに別のIDが付くことを確かめた。修正後のRust `preview_` は25件、Chromiumの対象1件は成功した。ログは `/tmp/soda-native-preview-helper-cross-debug.log` と `/tmp/soda-native-preview-helper-chromium-cross-debug.log`。

## 固定コミットの外部worktreeでの配布版検証

`b3c65161` の隔離した外部worktreeで整形、配布版の `--preview-helper`、候補登録の実OpenSSHと再起動、共有通知、実ブリッジ、worktree差分なしの6コマンドが成功した。ヘルパーのプロトコル6件、CLI68件、サーバー25件、通知プロトコル6件、通知サーバー6件の計111 Rust試験が成功した。既存表示許可と手動ヘルパーのChromium 2件、Vueクライアント80件も成功した。対象外にしたプレビュー試験1件は隔離OpenSSH用のサーバーフィクスチャとして起動し、実物理切断を観測した。正式な他OSと、アプリ本体の転送・ブラウザー表示は範囲外。ログは `/tmp/soda-native-preview-helper-exact-b3c65161.log`。

最終レビュー後の追加はT6で扱う。Aでの認証メモ失効とBでの対応する物理WSの終端を別の観測として扱う。

## T6 · 実runと選択機器の表示元だけの終了

二つの認証済み通常WSを維持し、別ペインにも現行ヘルパーを接続した。対象の実PTY run停止後と再起動後に旧ヘルパーIDの更新をそれぞれ拒否し、新しいペイン実行だけに別の表示先IDとヘルパーIDを発行した。別ペインの元IDは同じ接続のまま更新できた。対象Rust試験が成功した。ログは `/tmp/soda-native-preview-helper-t6-run.log`。

実OpenSSHでBを再接続して新しいヘルパーを起動した後は、実ChromiumのB画面だけを閉じた。物理SSHの終了操作を行わず、別ログインのBヘルパーが次回の更新で `preview_not_found` を得て終了1になった。表示元のAとCLIは接続中のままIDを維持した。対象Chromium試験1件が成功した。ログは `/tmp/soda-native-preview-helper-t6-browser.log`。

`0e271382` の固定外部worktreeで配布バイナリ、整形、Rustの対象26件、実Chromium/OpenSSHの2件、作業差分なしの5コマンドが成功した。前回の配布版と同じ本体を使い、この追加コミットで実runと既存物理SSH上の表示元WSの終了を再検証した。前回との固有試験の合計はRust112件、Vue80件、Chromium2件。ログは `/tmp/soda-native-preview-helper-exact-0e271382.log`。
