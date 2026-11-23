# タスク · SSH先の画像貼り付け

T1〜T4を独立点検する。各境界は対応する異常と、渡さないファイル・入力をテストする。

- [ ] T1: 画像の開始・分割・確定・取消の型、長さ、UUID、固定上限、Base64を検証する。
      対象: `crates/protocol/src/clipboard_image.rs` / [A1](research.md#a1--固定typescriptの分割転送)
      依存: なし
      AC: AC1, AC2
- [ ] T2: BのWSと既存brokerを同じ枠で結び、現在の対象とactor、保存前と結果公開前、切断と期限を検証する。
      対象: `crates/server/src/runtime/{ws,clipboard_images,panes/hub}.rs` / [A2](research.md#a2--現行の転送と既存の画像保存)
      依存: T1
      AC: AC1, AC2
- [ ] T3: 現行SSHの大型WSリクエストに画像分割の型を追加する。許可する接続とサイズに限定する。
      対象: `crates/server/src/runtime/machines/proxy/websocket.rs` と `ws.rs::large_relay_input` / [A2](research.md#a2--現行の転送と既存の画像保存)
      依存: T1, T2
      AC: AC1, AC2
- [ ] T4: 配布Vueの画像取得・順序・破棄を遠隔WSの経路と結線する。
      対象: `web/src/client.ts` と `web/src/components/WorkspaceSession.vue` / [A3](research.md#a3--端末と試験)
      依存: T1, T2, T3
      AC: AC1, AC2
- [ ] T5: 実SSH・実Chromium・実PTYで現在の対象、画像の保存先、入力と切断を確認する。API試験で未認証・閲覧専用・端末以外・別接続ID・別runを拒否し、取消・期限・失効後の新しい転送が通ることを確かめる。ブラウザーのローカル貼り付けが既存HTTPで成功することも実測する。
      対象: `web/tests` の実端末と機器のE2E / [A3](research.md#a3--端末と試験)
      依存: T1, T2, T3, T4
      AC: AC1, AC2, AC3
