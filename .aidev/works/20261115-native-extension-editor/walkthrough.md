# レビューガイド: Vueの現在登録editor

## 変更概要 / 目的
ヘッダー「拡張の登録」からuser/既知workspaceのprojectの現在文書を読み、完全なEntryを確認して追加・置換・削除する。既存の承認管理は別のまま、backendの現在APIだけを使う。元のNode版の移行・互換readerは足していない。

## 重要ポイント
- `web/src/registrations.ts` registrationBody: outer metadataだけencodeし、userのraw Entryはexact stringのまま。重複keyやoverflowを黙って別内容へ変えずnative parserへ届ける。read/recordは新namespaceのstrict shapeとdomain・生成key/target/id/version/effectを検証し、既存Controlを緩めない。
- `web/src/client.ts` registrationRead/editRegistration: 既存12秒/response上限/実same-session WS header/epochを使う。mutationの自動retryはなく、結果照会とmutableな入力objectを分離する。
- `RegistrationEditor.vue` submit/observe/readSource: source/draft/確認と最大1Observedを分ける。closeは草稿破棄（事前説明あり）とread停止だけでaccepted意図/IDは保持。結果観測はopen+readyのserial1read、累計30回/2秒、errorや予算後は手動単発。reopen/reconnectで回数resetしない。
- 同component invalidate: 再接続/対象変更はsource/確認を無効にし、コピー可能な草稿へ新versionを自動bindしない。auth unmountは全private値を破棄、遅いmutation/HTTPが復活させない。
- 同component editableJSON: backendからのcanonical Entryを表示するときだけ、prettyが64KiBを超えればcompact化する。編集と削除控えの両consumerを接続。userが入力したrawの再生成はしない。
- `App.vue` managementOpen: 通常modal/既存manager/neweditorを排他にし、terminal input/PaneView/PaneLayoutの所有を一貫してblock。既存survivor/queued-close guardを維持。
- focus: 消えた操作元からbodyに落ちた場合だけgeneration付きh2救済。手動照会のbuttonはaria-disabledと受付guardでnative disabledの遅いblurを避ける。readの遅い結果ではfocusを奪わない。

## 処理フロー
```mermaid
flowchart LR
 Scope[明示保存先 / current read] --> Draft[Entry生JSON]
 Draft --> Confirm[固定target/root/path/version/raw]
 Confirm --> Once[UUIDで一度POST / 実WS grant]
 Once --> Observed[既知ID / 最大1件]
 Observed --> Read[結果read / 自動累計30]
 Read --> Terminal[結果 / effect / cleanup]
 Read --> Manual[error・不明 / 手動単発]
 Terminal --> Fresh[明示現在read / 新しい確認]
 Manual --> Fresh
```

## 主要な変更 / 証拠
`web/src/registrations.ts`、`web/src/client.ts`、`web/src/components/RegistrationEditor.vue`、`web/src/App.vue`、`web/tests/registrations-browser.spec.ts`。新規browser17 +既存40、frontend120。current57/全18の単一runは正式test結果を参照し、coding中のscoped成功と混同しない。
重複raw・削除/disabled focus・canonical→editableサイズの保護を各1点だけ戻し、actual web/native build・指定assert失敗・source bytes/SHA厳密復元・再build正対照を確認。初回fixtureやfocus正対照の失敗も生出力を保持する。

## リスク / 制限
現在GNU Linuxの実peer/隔離serverの範囲。既存backendのfinite journal（32/確定後5分、restartで消える）を前提にし、404や不明を未実行とみなさない。file effect noneでもrunの一時停止はあり得る。package/SDK/業務service、残workspace/agent/desktop/media、他OS/正式性能はnative親で未完了。
