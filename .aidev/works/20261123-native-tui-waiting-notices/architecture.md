# 構造 · Linux端末版で操作待ちの件数を見る

```text
通常のTUI → 今のタブの管理WS → workspace/watchの登録
          ← 初期応答と変更イベント
          → 最新revisionの件数 → 同じ画面の見出し
```

## 境界

- タブ接続は通常入力と投影を優先して、通知要求IDをその一度の応答に結び付ける。通知の応答を待たず通常の制御を進める。通知ID、workspace、watch、revision、値を厳密に読む。
- 表示側は現在値から見出しを作る。見出しの更新はペインの本文と外側のカーソルを保つ。画面選択が前面の間は、通常のイベント待機と描画順を利用する。
- 新しく開いた通常タブの接続にも現在のworkspaceの購読を作る。移動元と接続を失った画面の件数は消す。明示ビューは既存の制御だけを使う。

## 依拠する既存の事実

- `crates/server/src/runtime/ws/notifications/live.rs::Live` はworkspaceへの初回応答と変更を同じソケットに送る。
- `crates/protocol/src/notifications/live.rs::Snapshot` は接続選択、revision、現在の最大64行を検証する。
- `crates/tui/src/connection/tab.rs::TabConnection` が管理WSと通常の投影制御を所有している。 `crates/tui/src/view/tab.rs` の切替と再接続は新しい接続と画面を扱う。

## 受入基準との対応

- AC1。初期値と変更を、現在の見出しの件数へ反映する。
- AC2。管理WSとworkspace・watchの一致に束縛し、古いrevisionを採用しない。
- AC3。現在の接続に一度だけ登録し、通常入力、描画と終了の境界を既存経路に任せる。
