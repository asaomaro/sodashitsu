# レビューガイド: current PJファイルのVue consumer

## 変更概要 / 目的
明示PJのファイルを画面から探し、読み、競合や不確定保存で入力を失わず編集する。新規利用向けのcurrent APIを直接使い、旧Node保存/認証/wireの引継ぎは追加しない。server/Coreは受入済みproducerを使う。

## 重要ポイント
- `web/src/files.ts`はexact DTO/byte budgetとhash、`client.ts`は実cookie/auth/connection世代・有界HTTPを検査する。save応答の不確定を通常失敗へ丸めない。
- `web/src/file-client.ts`はone actual readonly promise＋latest intent一つ。Root raw Source publicationとphase/selection/visibilityを受けてlease世代を変え、古いscopeの結果を採用しない。
- `web/src/file-operations.ts`は一つのdraftと最後のknown saveだけを保持する。文書IDを一度だけ送信し、unknownはmanual status、新read ticketと外部更新の明示選択で次の編集へ進む。
- `web/src/components/WorkspaceFiles.vue`はnative dialog/list/button/textarea。確認中も同じeditor DOMを保持し、IME/dirty/current intent/検索行/late focus/aria-disabledの開始guardを扱う。`App.vue`が所有し、PTY境界とbeforeunloadへ結ぶ。

## 処理フロー
```mermaid
flowchart LR
 A[明示current PJ] --> B[有限scope/list/search/read]
 B --> C[実hashとticket / draft]
 C --> D[既知IDへ一度save]
 D --> E[known receipt / manual status]
 E --> F[Saved後の新read]
 F --> C
 E --> G[unknownは入力保持 / 再送無し]
```

## 検証と確認したい限界
Unit358/browser25 unique、重要50 logical negativesのactual transform/build/named failureとexact復元、committed5519998の外部targetで恒久--filesとproduction HTTP-WS-TLSを検証した。fake transportのUI契約15caseと実privateFS/API/servedVue7caseを混同しない。cross/fresh finalは各0。

保存は外部writerとの最終検査→renameの完全CASや全ACL/xattr/電源断保証ではない。親全結合、上位Git/remote/operator/task.prompt/desktop/CLI-TUI/残Vue、他OS/正式性能・配布更新はこの子の完了に含まない。
