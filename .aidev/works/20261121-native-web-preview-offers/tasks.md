# タスク · プレビュー起動情報の引渡しと受理

- [x] T1 · 既存の準備IDとヘルパーIDを共有して、起動情報、表示元向けの読取り、受理と閉鎖、元依頼の状態の型を追加する。
      対象: `crates/protocol/src/web_preview/preparations.rs` と新しい起動情報型。 [調査](research.md#固定版で対応する処理)
      依存: なし
      AC: AC1, AC2
      既知の正規例 `http://p0123456789abcdef0123456789abcdef.localhost:5173/.soda-preview/bootstrap#` と英数字43文字のチケットを使う。異なるオリジン、ポート0・80・65536および先頭ゼロ、チケットの文字と長さ、余分な欄を拒否する。結果にチケットを返す入口は表示元向け読取りだけとし、上限を含め独立点検する。
- [ ] T2 · 既存のHubで、取得済み、登録済み、受理済みの遷移と期限を管理する。
      対象: `runtime/panes/preview/preparations.rs::Registry` と `Entry::proof`。 [調査](research.md#固定版で対応する処理)
      依存: T1
      AC: AC1, AC2, AC3
      登録したURLと現行の候補・所有者が崩れた場合の回収、25秒と30分の境界、受理前後の依頼元終了を独立点検する。受理済みを16件の同じ枠に含め、17件目を拒否し、期限または閉鎖で枠を再利用できることを試験する。25秒より起動情報の期限が先に来る場合も直前と等号で区別する。
- [ ] T3 · 通常WSとBの物理経路へ結線する。
      対象: `runtime/ws/preview.rs::start/deliver` と `runtime/ws/publication.rs::Authority`。 [調査](research.md#固定版で対応する処理)
      依存: T1, T2
      AC: AC1, AC2, AC3
      URLを含む出力だけを確かめるのではなく、状態・確認応答・閉鎖が二重確定しないことを点検する。実WSの依頼元、表示元、ヘルパーの資格、異なる物理peerを区別し、取得応答を確定後に止め、依頼元・表示元・ヘルパー・候補世代を個別に失効させ、旧応答を受信しないことを観測する。受理の確定直後に依頼元だけが閉じた場合は、受理成功と表示が維持されることを確認する。Bの物理送信の直前に現行性を再照合する。
- [ ] T4 · 隔離した配布版でA/Bの実WS、ChromiumとOpenSSHを試験する。
      対象: `web/tests/machine-preview-helper.spec.ts`、`runtime/panes/tests/preview_fixture_backend.rs` と `scripts/smoke --preview-offers`。 [調査](research.md#固定版で対応する処理)
      依存: T2, T3
      AC: AC1, AC2, AC3
      表示元以外へのチケット非公開、受理と終了を確認する。Bは確定した依頼・表示先・ヘルパーIDを記録し、取得応答の最初の物理書込み前に実SSHを切り、ブラウザーで未着を観測する。記録した旧IDを新scopeで使って拒否を確認し、新B、独立A、監視アプリへの接続0件を観測する。横断点検に含める。
