# 構造: 現在パッケージの導入管理

## アーキテクチャ概要
単一current登録を権威とし、packageはhost registrationへ依存する。hostはpackageへ依存せず、serverが両者を結ぶ。CLI管理は明示local scope、実行許可は既存host/実画面grantが所有する。

```mermaid
flowchart TD
  CLI[sodactl plugin] --> Store[package management Store]
  Store --> Format[PackageHeader / Package]
  Store --> Edit[host ConfigEditStore current CAS]
  Store --> Persist[persist Context / pinned IO]
  Edit --> Persist
  Server[server checked resolver] --> Verify[package verify in Context]
  Verify --> Format
  Verify --> Persist
  Controller[host Controller prepare] --> Resolver[LaunchResolver checked seam]
  Resolver --> Server
  Format --> Reg[host registration Entry / PackageRef]
  Edit --> Reg
```
Resolver→Serverは実行時trait dispatch、crate依存ではない。矢印は利用/処理委譲を表し、host→packageの依存は追加しない。

## コンポーネント / モジュール
- `host/registration/package.rs`（新規）: strict PackageRef、current Entryのbinding計算/検証。package保管rootやfile IOを知らない。registration featureでsha2/uuidを有効にする。
- `persist/src/artifact.rs`（新規）: ParentDirの限定的なcreate-only準備file・entry一覧。Context一致/owner/mode/identity/no-follow、実FDとcleanupの所有。public登録effectを記録しない準備処理と明記する。
- `host/store/edit.rs`: trusted `inspect_in(ctx,location)`/`edit_in(ctx,location,version,edit,check)`。checkはread-only・同一Context内Result。既存async inspect/editの意味を保持し、edit_inもvalidate/lease/CASを迂回しない。
- `package/bundle.rs`: header検査をPackageHeaderへ抽出、Packageはpayload/full hashの検証を加える。headerだけでverifiedを返すAPIは作らない。
- `package/managed/`（新規）: location解決・artifact配置・有界inventory/full検証・登録編集・一覧DTO。shared poolとwriter gate、実IOの所有を保持する。
- `sodactl/plugin.rs`と必要な新規管理module: strict scope/operation引数、既存observerのsignal/timeout/commit完了待ちに接続。未知結果の自動再送なし。
- `host/controller/runtime.rs`: `select_checked(desired,ctx)`をprepareから呼ぶ。既定はmanaged拒否、通常Entryをselectする。
- `server/runtime/extensions/package.rs`（新規）: state directoryとDesiredの実scope/rootでverifyし、Registeredの実行選択へ接続。偽grantや任意rootを注入しない。
- `web/src/extensions.ts`: strict current package DTO往復。既存編集画面の部品/挙動は変更しない。

## インターフェース / データモデル
PackageRefはdesignの4fields、Entry.package省略は通常未管理。binding digestはenabled=false/packageなしのcanonical Entry。管理参照は実行許可を含まない。元headerはprivate metadata、登録の複製台帳ではない。

management Storeの公開操作はinstall/list/enable/disable/remove。pool Operationの外側Persistence Errorと内側の固定management Errorを分け、返却reportは登録effect/cleanupとartifact stateを保持する。artifactのIDは受付時に確定させ、worker結果を失ってもmonitor/reportで保持できるhandleを用いる。具体的なRust型名は実装で確定するが、取消で既知IDが失われる形にはしない。

`verify_in(ctx,location,entry)`はpoolを起こさず、header・宣言tree・mode/owner/hash/total/manifest bindingと現在targetを検査する。container全bytesの常駐複製は不要で、1fileずつ有界bufferでhashする。listはheaderだけでunverifiedと返す。

## 処理フロー / シーケンス
```mermaid
sequenceDiagram
  participant C as CLI
  participant M as management worker
  participant F as private artifact
  participant R as current registration
  C->>M: admit scope / command / deadline
  M->>R: inspect stable current source
  M->>F: create UUID / bounded files / header
  M->>F: verify inventory and content
  M->>R: lease + CAS + prepare registration
  M->>F: final read-only check inside commit
  M->>R: one atomic publication
  M-->>C: registration effect + retained artifact + cleanup
```
取消が準備中ならpublic登録はnone、配置残存は別report。commit中なら実workerがcheck/publication/cleanupを終えるまで保持し、取消要求を成功した取消に置き換えない。caller dropでworkerを放棄しない。

install開始時snapshotと最終snapshotのDocument/存在/元file情報の対応を照合し、自分のpackagesディレクトリ初期化による親metadata変化だけを許容する。準備中の無関係Entry変更も競合として返す。最終version取得後の変更は既存lease/CASで拒否する。scope rootは既存の明示directoryを要求する。listはroot欠落時も作成しない。

enableはfull検証→enabledだけのCAS→commit内full再検証。disableはpayloadなしでenabledだけをfalseへ。removeはbindingが一致するmanaged登録だけを削除し、全artifactを保持。更新も既存bindingを確かめ新UUIDを配置しdisabledへ置換する。project承認は既存digest別管理のままで、新Entry digestへの自動承認なし。

host prepareは同じContextをserver verifierへ渡す。元の登録/承認recheck→準備→登録/承認recheck→admitの順序を維持し、実行できないartifactはPrepareErrorになる。OS sandboxとは扱わない。

## 設計判断
別台帳の二重commitと起動毎の再展開はD2により不採用。既存single commit・pinned IO・real ScreenPortsを維持する。準備済codeを全自動cleanupしないのは、登録結果不明時にも登録先のcodeを消さないため。通常未管理Entryと新managed Entryはcurrent仕様の正規unionであり、互換readerではない。

## tasksへの申し送り
子01はmetadata/header/persist/同Context保存、install/list/CLI/DTOとmanaged既定拒否を担当。子02はenable/disable/remove、実server verifierと対応CLIを担当。両者で共同して現在要件を満たすため親でRust/Node実配布物→導入→実grant→起動/停止/再起動/改変拒否、実Vue、committed外部smokeを確認する。子01だけでAC5等を受入済みにしない。重要taskごと独立点検、子cross/fresh review、親のfresh finalと修正再reviewを省かない。
