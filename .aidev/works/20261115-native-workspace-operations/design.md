# 仕様: nativeタブ・ペイン操作

## 概要
有効なSessionDocumentから純粋な構造変更候補を作り、既存Hub actorでPTY生成/回収と永続化を直列実行する。現在のRESTに単一の操作入口を追加する。全state置換や旧API変換は提供しない。

## 設計方針
木編集/焦点修復はdomain、OS process/保存/通知はserverの既存所有者へ置く。groupsと空間UIを後続に分ける。clientでstate全体を作る方式は並行操作を消すので採らない。層境界は維持するが、process/保存失敗の状態遷移をarchitecture工程で固定する。

## 対象範囲
- domain `operations.rs`（追加）、`lib.rs` export、専用純粋テスト。
- server `runtime/panes/{mod,hub,topology}.rs`、`runtime/http.rs`、専用runtime試験。
- current API文書、smoke入口とaidev記録。

## 依拠する既存の事実
- `model.rs::Tab/Layout`, `validate.rs::layout/snapshot`, `SessionDocument::new`: schema1、UUID、深さ/文字数/完全葉集合/焦点を検証。
- `panes/hub.rs::State::{publish,launch,execute}`, `panes/mod.rs::Hub::call/preflight`: 直列accepted intent、64pane、明示shell/cwd。
- `http.rs::{admit,operate,target}`: 認証、Origin/Host、8KiBbody、canonical UUID、エラーHTTP写像。
- `storage.rs::StateFiles::save_domain`: expected保存状態との比較、atomic replace。詳細はresearch F1〜F5。

## インターフェース / データ構造
`POST /api/v1/workspace-operations`、JSON、既存session cookie必須、返答200。deny_unknown_fieldsのtagged enum（op）を直接decode。IDはcanonical nonnil UUID文字列だけ。body8KiBを維持。

- `add_tab {workspace_id,cwd,shell}` → `tab_id,pane_id`。新tab末尾追加、新tabへ焦点。cwd/shellは必須絶対path。
- `split_pane {pane_id,direction,ratio,cwd,shell}` → `pane_id,split_id`。既存葉をfirst、新葉をsecond、ratioはfirst割合。right/down、0<ratio<1、zoom解除、新paneへ焦点。
- `close_pane {pane_id}` / `close_tab {tab_id}` → `closed:true`。最後は親をcascade削除。
- `focus_pane {pane_id}` → `updated:true`。対象workspace.active_tab/tab.focused/global focusを一致、同tabで別pane zoomなら解除。
- `rename_tab {tab_id,label}` / `rename_pane {pane_id,label}` → `updated:true`。tabはstring、paneはstring|null。domainの16KiB上限（HTTPは8KiB）とNUL禁止。
- `move_tab {tab_id,before_id}` → `updated:true`。同workspace内の現行anchor直前、nullなら末尾。自身anchor/他workspace/存在しないanchor拒否。
- `resize_split {split_id,ratio}` / `zoom_pane {pane_id,enabled}` → `updated:true`。zoom有効時はそのpaneへ焦点、無効時は対象paneがzoom対象の場合だけ解除（他zoomを意図せず解除しない）。

Domain `SessionDocument::plan(Edit, saved_ms) -> Result<Change,EditError>`、Changeは新document、added:Vec<Pane>、removed:Vec<Uuid>、JSONへ独立変換するtyped outcomeを持つ。Editは上のtagged enum（schemaを増やさない）。InvalidInput/NotFound/Limit/Entropyを区別。新IDはnew_id、候補は必ずSessionDocument::newで確定。利用者向けpayloadのID decodeではcanonical nonnilを要求。

## 振る舞いの詳細
- 純粋編集はcurrentをcloneして局所変更。背景tab closeでglobal focusを奪わない。focusが失効した場合だけ当該workspace.active tab→そのfocused paneを選ぶ。workspace自体が消えたらglobal focus=null（既存Removeと同じ）。
- close pane: 葉を除去しsplit兄弟を昇格、残存split UUID/比率/方向は維持。focused pane削除なら木の先頭葉。close tab: 残存tabの順を維持しactive削除なら先頭tabへ。pane closeのzoomは解除。
- Hubはplanとpreflightを先に完了。addedがあり64slotを越えるならspawn前429。生成時は新run UUID→launch→save/publish→slot登録。save失敗ならstop/finishし、回収不完了はfault。
- 削除はremovedすべてstop→retire→save/publish→slot除去。save失敗では旧domain/slotを残し、停止済の実状態をslotへ保持する。既存StateFiles::workは失敗時faultとなるため、新mutationは拒否しshutdownで回収を完了する。成功削除だけstate_changed通知。
- metadata編集はPTYを触らない。rename後のslot.paneは候補から更新する（起動設定を将来staleにしない）。候補publishは既存actorのみ。
- caller取消はHubの独立jobを止めない。authは既存受入/実行時検査を維持。global構造変更はworkspace削除同様の明示intent（run/CID fence不要）、入力/resize/stopは従来通りfence必須。

## ドメイン固有の考慮
新規利用専用、設定引継ぎ/旧schema/暗黙シェルなし。PTy出力やFD/Cell16は変更しない。現行保存構造のschema変更なし。既存Vueはstate更新を受信するが空間UI受入とは扱わない。

## エラー処理 / 異常系
無auth401、shape/ID/比率/名前400、対象/anchor不存在404、自己anchor等400、budget429、spawn/save失敗503。保存失敗や10sHTTPtimeout後は副作用不明として再実行を保証しない。重複要求の自動再送なし。回収不完了はShutdownIncomplete/fault、成功と偽らない。

## 受け入れ基準との対応
- AC1: fixtureが作成したworkspace UUIDと明示tmp cwd/test shellをadd/split要求へ渡し、返却IDをstate_read/PTY入力で確認。
- AC2: fixtureの存在しないprogram/不正ratio/UUID/深さ/64paneと保存障害を入力し、domain不変・子プロセス回収を確認。
- AC3: fixtureのnested layoutにclose要求を渡し、cascade/木collapse/残存ID/対象PID終了と非対象PTY継続を確認。
- AC4: fixtureの現行ID/他workspace ID/古いanchor/不正名前を操作へ渡し、focus/順序/zoom/ratioを保存snapshotで確認。
- AC5: fixtureのAPI応答/WS state_changed/保存ファイルを照合、同一隔離stateを通常再起動し同UUID/not_running、明示startを確認。保存worker pauseによるcaller切断と保存失敗をserver unitで検証。
- AC6: 未認証/不正Origin/body/UUIDの実HTTP試験、domain/server scoped test、外部committed worktree smoke、fresh final reviewとlocal task commitsで確認。
