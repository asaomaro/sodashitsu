# タスク · 開発Webアプリの表示先

## 実装方針

固定TypeScript版の画面単位の許可、90秒と32件を使う。Rust版の現在runと元WebSocketの所有、配布CLIとVue端末の通常経路を広げる。T1の型と状態、T2の所有と送信、T3のVueでの要求の順序と寿命に独立点検を掛ける。T4の実試験と文書はcrossで確認する。検証したタスクごとにローカルへコミットする。

## 検証方針

固定版 `PreviewService.watch/unwatch/viewerList` を起点に、同じ画面、別画面、別対象の入力と結果を照合する。時計は状態・期限と実Chromiumの更新に分けて制御する。実OpenSSHの2台は隔離stateと現行の実ペイン用CLIを使う。配布版のsmokeは作業フォルダーの外で行う。 [調査の入力と実験入口](research.md#実装アンカー)

## タスク

- [x] T1 · 表示先の型、専用の有限状態、更新と期限を実装する。
      対象は `crates/protocol/src/web_preview.rs` と `crates/server/src/runtime/panes/preview.rs`。 [固定版のアンカーA1](research.md#実装アンカー)
      依存: なし
      AC: AC2
      点検では同じ接続・画面・現在runで更新時の同じID、別接続での別ID、別接続が期待IDを指定した更新・解除の拒否、別の稼働runを同じ画面で指定した拒否と元ID・期限を確認する。明示的に元許可を消してから登録した別対象は新IDになる。期待IDの一致と省略時それぞれの解除結果、32件目と33件目、満杯時の更新、単調時刻の89秒と90秒、回収後の登録と8192バイト以内の一覧を確認する。
- [x] T2 · 通常WS・選択機器・実ペインの同じ状態を結ぶ。
      対象は `runtime/panes/hub.rs`、 `runtime/ws/preview.rs`、既存の `runtime/ws/publication.rs`、 `runtime/pane_invocation/preview.rs` と `crates/sodactl/src`。 [現在のrunと送信のアンカーA2](research.md#実装アンカー)
      依存: T1
      AC: AC2, AC3
      点検ではログインとTerminalClientからの登録、別ペインと旧runの拒否、実ペインでの同じrunにいる2件の一覧、CLIの余分な対象指定拒否を確認する。既存WSの確定直前の同期点で要求を止め、元WSを閉じてから解放すると同じ実ペイン内CLIの元の一覧が変わらない。確定後・物理応答前の同期点では独立した実ペイン資格から新しいIDが1件見えたことを確認する。runまたはBの元接続を失効させてから解放し、旧WSには成功IDが届かず、実行を更新したペインまたは生きたBのCLIの一覧から旧許可が消えることをそれぞれ確認する。ほかの候補管理の結果と枠は別に維持する。
- [x] T3 · 既存のVue端末で表示を許可・解除できるようにする。
      対象は `web/src/components/WorkspaceSession.vue`、同コードが所有する許可表示、`web/src/client.ts::control`。 [画面のアンカーA3](research.md#実装アンカー)
      依存: T2
      AC: AC1, AC3
      点検では現行pane/runを選んだときの操作の有効化、明示の許可と解除、別パネルと元接続の識別を確認する。登録を保留して閉じる操作では、表示をすぐ失い、受理済み登録の後に同じ画面が解除される。接続のタイムアウト、runと選択機器の交代、30秒の更新、閉じた画面の更新停止、失効後に明示操作なしで再登録しないことを試す。
- [x] T4 · 独立の実ブラウザー、実PTY、実OpenSSHと利用文書で受け入れる。
      対象は `web/tests/machine-pane-questions.spec.ts`・`scripts/machine_question_fixture.py` を使う表示先の隔離試験、 `scripts/smoke` と `docs/sodactl.md`。 [固定版と隔離fixture](research.md#実装アンカー)
      依存: T2, T3
      AC: AC1, AC2, AC3
      点検ではChromiumの複数画面と実ペイン内の `sodactl preview viewers` でIDを照合する。実機器BのWSを物理切断した後、再許可より先にBの実ペイン内CLI一覧から旧IDが消えることと、Aで旧scopeを使う接続が拒否されることをそれぞれ確認する。新scopeで明示許可すると別のID。Aの実CLIは元のIDを返す。途中でパネルを閉じる試験は実送信だけを保留し、元の登録を先に通してから同じ画面の解除の送信と実CLI一覧の回収を順に観測する。
- [x] T5 · ログアウトがまだ保存中でも認証失効後の表示先を回収する。
      対象は `runtime/panes/preview.rs` と既存の接続資格の参照。
      依存: T2
      AC: AC2, AC3
      2つの通常認証の表示先を同じ実ペインに登録する。片方のログアウトが認証を失効させ、保存が止まっている間に、実ペインの一覧が有効な一方だけを返すことを確認する。選択機器の物理切断で元の扱いが維持されることも回帰検証する。
