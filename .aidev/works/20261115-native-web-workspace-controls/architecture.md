# 構造設計: dialogと端末選択の所有

## アーキテクチャ概要
既存Clientを通信/selected端末の所有者、Root Appを利用者の選択とaccepted promiseの所有者に維持する。純粋tab componentへ非同期処理を置かない。

```mermaid
flowchart LR
  Tabs[WorkspaceTabs: focus/確定] --> Root[App: 選択/intent/pending]
  Dialog[native dialog: 入力/取消] --> Root
  Root --> Client[typed単発HTTP/既存WS Client]
  Client --> Server[現在Rust構造API]
  Client --> Root
  Root --> Terminal[選択端末/paint readiness]
```

## コンポーネント / モジュール
- workspace.ts: current構造Editと厳密outcome parser、通信/DOMなし。
- Client: auth/epoch/body予算の既存経路で単発要求。409後のstate_readは状態の取得のみで、結果を推測/変更要求を再送しない。
- Rust domain/Hub: close_tabの確認pane集合を現在の集合とactor実行時に照合し、違えばIO前に409。UIの通知到着順だけを安全条件にしない。nullable配列fieldはcurrent明示global(null)と条件付きcloseを区別し、旧wireを推測して救済しない。
- WorkspaceTabs: propsからtab/roleを表示、左右/Home/Endによるfocusとclick/Enter/Space確定。RootへIDを通知するだけ。
- App: dialog開始時に対象とopenerをcapture、確定時にtarget/revisionを確認。accepted promiseはdialog close後もRootが保持する。
- TerminalPane: initial paint readinessを維持し、選択経路に応じたautoFocus指定に従う。blockedはdialogまたはpending。

## インターフェース / データモデル
current domain/wire/schema1は変えない。App modal intentは型と対象UUID/表示用名称/件数、local selectionRevision。Tabsはtabs/active/disabledとselect。単一selected描画を継続する。

## 処理フロー / シーケンス
- 未送信: button→target capture→dialog→Escape/取消なら入力破棄/opener復帰。
- 送信: confirm→pending=true→Client.edit。dialogは閉鎖可能、promiseはRootに残り、新mutationと端末入力は抑止する。
- 成功: add/splitで同revision/readyなら新pane選択→初回paint→focus。それ以外は後から選んだ作業/focusを維持。rename/reorderは選択不変、closeは既存state watchで後継か空へ。
- 失敗/epoch失効: 再送せずnotice。開いたdialogにも表示、閉じていれば開き直さない。finallyでpending解除。dialogが開いているなら内部のfocusを維持し、外側へ戻さない。閉鎖済みの場合も同じselectionRevisionで、利用者が別要素へfocusを移していないときだけ現存opener/利用可能な後継へ復帰する。送信後に別選択/別focusへ移動した場合は失敗でも奪わない。
- auth_required: modalを閉じ、accepted promiseは保持。隠れたmodalが次ログインの入力を妨げない。

## 設計判断
新しいstore/actor/依存は不要。dialog子componentにpromiseを持たせる方式はcloseで所有が曖昧になるため採らない。WSによる他clientのfocusをローカル選択へ自動適用しない。PTY通信待ちのあるtabは手動確定とする。

## tasksへの申し送り
typed通信→UI/初回focusの結線→実browserの順。前二つは重要taskcheck、最後はcross/fresh final。focus条件はdesign R1指摘を修正済みで、別選択/非readyの場合を含めて検証する。
