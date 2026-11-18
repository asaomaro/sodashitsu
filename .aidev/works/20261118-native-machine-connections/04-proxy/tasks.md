# タスク: 接続先の公開 API・転送・最小 CLI

親 design / architecture の HTTP・WS・metadata と CLI を公開する。
実装の前提は 03-ssh の受入済み catalog、actual CallerGrant、接続世代、realm。各「依存」はこの葉のタスク間だけを示す。
Vue は 05-ui、2 台の実サーバでの機能全体の受入は親の T6 で行う。

## 実装と検証の境界
- Bの既存許可経路とAの転送先を合わせる。scopeを別世代へ送らず、Bの実 session/接続/run を使う。
- GET machines は 128 KiB の管理情報。summary は別の有限packet、変更時だけ通知する。
- 中間の認証・保存・プロトコル・IO は個別の独立点検後にローカルコミットする。DOC/試験のタスクは cross にまとめる。
- 既存の Node 版や稼働インスタンスに触れず、実接続試験は隔離済みのテスト環境で行う。

## タスク

- [x] T1: 管理一覧・変更・receipt・scope open を通常の認証入口に接続
  対象: research A3/A4、runtime/http.rs::router/admit、runtime/http/machines.rs（新）、machines/{mod,catalog,manager,operations,scope}.rs
  依存: なし
  AC: AC1, AC2, AC3, AC4, AC6, AC7, AC8, AC9
  点検: taskcheck（actual owner、厳密 DTO、有界出力、boot/revision/generation を跨がない）。
  検証: 同一 intent/異なる intent/別 owner、旧 boot、未知/古い世代、停止、auth と Host/Origin、変更待ちと確認済み結果の分類。catalog と実 connection 情報の混在世代を公開しない。
- [x] T2: scope 固定の HTTP proxy を実 B へ接続
  対象: research A4、runtime/bridge/dispatch.rs::path_allowed、runtime/machines/proxy.rs（新）、scope::Pin、runtime/http/machines.rs
  依存: T1
  AC: AC3, AC4, AC5, AC6, AC7, AC8, AC9
  点検: taskcheck（実送信・採用の current、許可経路、既知応答/送信後不明、IO 終了の所有）。
  検証: A と B の同 UUID、秘密/redirect/Set-Cookie/Origin/Host の分離、パス/サイズ、実B status 維持、送信後切断/失効と自動再送無し、非許可操作。
- [x] T3: scope 固定の WS proxy を remote の現行端末契約へ接続
  対象: research A4、runtime/http.rs::websocket、runtime/ws.rs、bridge/dispatch.rs、machines/proxy.rs、scope::Pin
  依存: T2
  AC: AC3, AC4, AC5, AC6, AC7, AC8, AC9
  点検: taskcheck（実 lease、双方向有界 IO と終了、remote ACK/run/input 所有、旧 pin）。
  検証: 実 soda.v1 welcome/購読/入力/resize、別 realm/旧 run 拒否、遅い受信先、物理切断と実 join、root 側への誤入力防止。
- [ ] T4: 有界 metadata と購読を通常 WS に接続
  対象: research A4、bridge/summary.rs、machines/catalog.rs::changed、manager.rs の current link、runtime/ws.rs
  依存: T1, T3
  AC: AC2, AC3, AC4, AC6, AC7, AC8, AC9
  点検: taskcheck（summary/terminal 分離、実変更と世代、有界共有、購読終了の実回収）。
  検証: 一回の初期値、実 Source 変更、coalesce、無購読時に summary 用の B 向け IO 無し、切断後の遅い更新拒否、過大値と B private 再帰購読拒否、通常 welcome 維持。
- [ ] T5: sodactl の管理と remote 読み取りを実 API へ接続
  対象: research A5、crates/sodactl/src/{main,client,operations}.rs、machines.rs（新）、公開 machine API
  依存: T1, T2
  AC: AC1, AC3, AC4, AC5, AC6, AC8, AC9, AC10
  点検: taskcheck（actual session/明示 machine ID、同じ receipt、失敗と不明、local への誤送信防止）。
  検証: list/add/replace/rename/enable/disable/remove/reconnect/status/cancel と --machine の state/pane read、unknown を再送しない、既存 local CLI を維持。
- [ ] T6: 結合確認と利用手順を整える
  対象: research A7、scripts/smoke、.aidev/config.yml、docs、子 test-result/review
  依存: T1, T2, T3, T4, T5
  AC: AC3, AC4, AC5, AC6, AC7, AC8, AC9, AC10
  点検: doc/test の差分は cross。全結線を独立レビューする。
  検証: root auth→scope→実B HTTP/WS/CLI と native shutdown。正式な外部 worktree の検証は test 工程で消化する。
