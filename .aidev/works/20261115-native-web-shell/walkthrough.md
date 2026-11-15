# レビューガイド: native Vue基本画面

## 変更概要と目的
Rustの実PTYをブラウザから日常操作する最初の導線を作った。新規ログイン、workspaceの作成/選択/停止/起動/削除とnative端末の入力・表示・再接続を直接結線する。Vueの固定assetsはRustへ埋込み、製品serverはNodeを起動しない。画像・複雑layout・全設定・各agent/serviceは親T6以降へ残し、このworkの完了とは区別する。

## 重要ポイント
- app VTを解析するのはRust ownerだけ。public xtermには確定cellから生成した描画用制御だけを書く。native幅を公開Unicode providerへ反映し、serverへrenderer固有profileを送らない。
- producerは片側編集後の不完全wide glyphを空白columnとして描画projectionへ公開する。raw parser/diagnosticsやCell16byteは変更しない。consumerはwidth2/継続0の対応を必須にし、不正rowをpaint/ACKしない。
- begin/rowsはpending、commitで参照中の辞書だけ確定。public write完了と同epoch/selectionを確認してACKする。first paint前はstdin/Tab/全選択/公開focusを有効にしない。終了後のUI/copyとPTYへの入力許可を分ける。
- WS raw inputは同connection/runへ送る。未送信tailだけを結合し、送信中bytesは変えない。8KiB chunk/64KiB queue/32 jobs、結果不明や切断後の自動再送はしない。accepted IOのownerは既存Rust runtimeに残る。
- local selectionは他clientのfocusで切り替わらない。古い購読のframeをdrainして解除してから新しいrunを購読する。6回の連続失敗は手動再接続待ちになる。

## 処理フロー
```mermaid
sequenceDiagram
  participant P as PTY
  participant R as Rust owner
  participant C as Browser model
  participant V as Vue/widget
  P->>R: raw bytes
  R->>R: native parser / bounded semantic rows
  R->>C: begin / changed rows / commit
  C->>C: strict fields / run / sequence / columns
  C->>V: atomic snapshot
  V-->>C: public write complete
  C->>R: ACK (same epoch)
  V->>C: key / committed IME / paste
  C->>R: bounded raw input (same run, no replay)
  R->>P: accepted owned write
```

## 主な入口
- `crates/terminal/src/render.rs:28` — incomplete wideの現在のcolumn表現。`488`の計測/生成passは同じ判定とchargeを使う。
- `crates/server/src/runtime/ws.rs:64` — canonical raw bytesのdecode。`166`のsnapshotと`323`のsubscription/ACK/入力の接続。
- `web/src/protocol.ts:191` — strict row layout。`207`のcurrent/pending transaction。
- `web/src/client.ts:40` — CID/epoch/run、request/selection/reconnectの所有。`270`は未送信inputの予算と結合。
- `web/src/terminal.ts:97` — native rowsのpublic widget差分描画とwrite callback。
- `web/src/components/TerminalPane.vue:34` — paint readiness/IME/clipboard/focusの結合。
- `crates/server/src/runtime/assets.rs:33` — 固定pathのembedded配信。

## 検証と制約
`test-result.md`にunit/scoped/browser、fix-only負対照/完全復元、committed external smokeを記録する。ブラウザfixtureは配信JSとworktree distのbytesを比較し、externalのtargetはrootと分離する。実機OS/browser/IME、emoji fontの字形、正式Node性能比較は親の検証へ残す。形式変換/旧版の引継ぎ/互換readerは追加しない。
