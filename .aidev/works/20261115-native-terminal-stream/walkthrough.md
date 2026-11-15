# レビューガイド: native端末の継続配信

## 変更概要 / 目的
Rust唯一の端末parserからcurrent描画snapshot/差分を配信し、接続切断から通常再接続できるようにする。旧Nodeの状態やPTYを取り込まない。Vue/TUI adapterと画像等の全機能は親後続。

## 重要ポイント
- 可視文字とraw後続だけではREP/途中UTF8等を復元できないため、parserをserverに残しsemantic描画を送る（D2）。clientはapp VTを再解析しない。
- owned Rowの全mutable参照でrevisionを更新、clone/serdeで新identity。cacheは現行両buffer行のみ、snapshotはArc共有。budgetは最後の参照まで所有する。
- begin/row pages/commitで画面を原子的に切替え、paneごと未ACK1件だけ。ACK待機は最新watchへまとめ、期限/不正ACKで接続を閉じる。PTY/query ownerは送信を待たない。
- HTTP入力/resize/stopはsame-sessionのlive connection UUIDとrun UUIDを再確認する。通常restartはUUID/configを保持するだけでprocessは明示start。

## 処理フロー
```mermaid
sequenceDiagram
 participant P as PTY/parser owner
 participant W as WS sender
 participant V as Current renderer
 P->>W: immutable latest snapshot
 W->>V: begin + changed rows + commit
 P->>P: continue input/query; coalesce latest display
 V->>W: pane_ack(run, sequence)
 W->>V: next transaction from last committed base
```

## 主要な変更箇所
- crates/terminal/src/render.rs:304 — compact row/semantic state、shared budget/Arc cache。
- third_party/alacritty_terminal/src/grid/row.rs:17 — opaque identity/revisionと全mutation。
- crates/server/src/runtime/panes/render.rs:28、owner.rs:215 — lazy watch/sequence/deadline/EOF/last unsubscribe。
- crates/server/src/runtime/ws.rs:129 — transaction pages/ACK/認証/期限/peer close flush。
- crates/server/src/runtime/lifecycle.rs:182、http.rs:317、panes/hub.rs:182 — current grant/run/status/保存後のdomain配信。
- crates/server/tests/terminal_stream.rs:293、scripts/native_ws.py:4 — 実WS current consumers、通常restart/複数session/slowreader/容量の検証。

## リスク / 確認したい点
copy payloadの予算はallocator/RSS上限ではない。正式性能・各OS実機・画像/clipboard/IMEとVue/TUI全体は未受入。126unique試験と外部committed15smoke、fix-only正負/復元2件、cross/fresh finalは通過。人間reviewは未実施。
