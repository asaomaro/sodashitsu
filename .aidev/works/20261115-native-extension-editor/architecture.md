# 構造設計: 登録編集画面の寿命

## アーキテクチャ概要
既存backendはそのまま。新namespaceの型とclient、editorの草稿/確認/観測、Appの入力所有を分ける。

```mermaid
flowchart LR
 App[App / 管理dialog排他 / 端末block] --> Editor[RegistrationEditor / stage + focus]
 Editor --> Source[source + draft + confirmation]
 Editor --> Observed[最大1意図 / 累計30自動照会]
 Source --> Client[既存Client / epoch / 実WS header]
 Observed --> Client
 Client --> Model[registrations / strict current validation]
 Client --> API[既存認証HTTP / 実保存owner]
```

## コンポーネント / モジュール
- `registrations.ts`: Target/Source/Edit/Record、target/ID/version/生成key等の整合、raw JSONを変更しないbody組立。DOM・fetch・timerを持たない。canonical Entry検証はextensions.tsからexportして利用。旧Controlのshape/error集合は変えない。
- `Client`: 既存http/ready/epoch/connectionを通してread/edit/operationを実行し、read応答のtarget/record ID・mutation intentを照合する。editorのstage/focusを知らず自動mutation retryをしない。
- `RegistrationEditor.vue`: native dialog、選択target・source・draft・confirmation、最大1Observed、1read cancel/generationとtimerを所有。状態を無制限storeに積まない。明示closeは未送信draftを説明付き破棄、accepted結果は保持。auth unmountではprivate全削除。
- `App.vue`: 既存ExtensionManagerとeditorと通常modalを排他にし、managementOpenをinput/PaneView/PaneLayout/新操作へ一貫適用。current workspace一覧を渡す。focus survivor/close guard等は保持。
- `tests/harness.ts`/新browser spec: 実Rust/Node/WS/API、DOM/送受信要求でUIを観測。画面機能をfixture clientだけで合格にしない。

## インターフェース / データモデル
正典はdesign「型 / validator / API」。SourceVersionはreadのsource token、Entry digestとは別。Editのrawはexact string（最大64KiB）、outer JSONだけ通常encode。Source/Recordはstrict current envelope。Observedは一つのUUID/target/root/path/version/kind/id、返却record、send/lookup診断、settled、自動照会累計を持つ。正確なUI型名はT2で局所定義する。server accepted ownershipとUI観測を分け、UI closeを取消に変換しない。

## 処理フロー / シーケンス
1. 明示read→Source取得・target一致。missingはready空文書、診断は編集不可。
2. 編集→exact rawと旧source/versionを保持。確認でsnapshotを固定し取消focus。新versionを古い草稿へ自動bindしない。
3. 確定→UUIDを一度生成→client POST。sourceを無効化、Observedと送信promiseはclose後も残す。
4. HTTP settled後だけknown IDをread。open+ready中だけ1read、2秒間隔で累計30回まで。error/404/予算超過は診断・IDを残して自動停止、明示単発readだけ可能。close/reconnectで予算resetなし。
5. terminal/明示unknown了承→新しい現在文書をreadして次の明示操作。失敗からmutation自動再送なし。
6. workspace cwd変更/消失・再接続はsource/confirmationを無効化し、未送信draftはコピー用に保持する。明示の入力破棄/read以外で新versionを付けない。auth_required/unmountは全privateを消し遅い結果も復活させない。
read完了/結果更新はfocusを奪わず、stage操作と失われたfocus元だけをgeneration付きで移す。queued closeは現在dialog.openも検査する。

## 設計判断
design D2–D4に従う。新backend経路、旧reader、暗黙のproject承認、汎用global edit store、別poll workerは不要。rawの厳密保存でnative parserの不正入力拒否を回避しない。UIは1つの小さいcomponentで、その中でもsource/確認とObserved/read所有を明確に分ける。

## tasksへの申し送り
12–16product files見込で不可分の小〜中規模、subtaskなし。T1モデル/clientとunitを重要点検、T2 editor/Appと実browserを重要点検、T3不足browser/docs/configはcrossへ。T3でproduct状態修正が出ればその差分も重要点検へ追加する。各taskはroot実装・local commit。全cross→正式test（外部独立target全18＋全browser）→fresh final→local deliver後に次leafを継続。
