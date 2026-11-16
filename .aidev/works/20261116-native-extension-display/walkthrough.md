# レビューガイド: native extension display family

## 変更概要 / 目的
Rust/Node拡張が現在NDJSONでpanel/bandを作り、認証済みVueが現在scope・版・能力の範囲で表示する。旧Node版の保存/初回移行/互換経路は持たない。子はcore/runtime/renderer/consumerの4境界、親は実結合を受け入れる。

## 重要ポイント
- `crates/display`がstrict command/value/有限Model、`crates/extension-host`のweak linkとcurrent Authority、`crates/server/src/runtime/displays`がBroker/実grant・view・有界delivery/rawbody/journal/owned preferences IOを所有する。
- Hub publicationからRegistry→Doc→Modelへscopeを同期し、古いwatchから再公開しない。失効とlate IO/handlerが新しい面を作らない。accepted処理はcaller dropで所有を失わない。
- current WebSocketでmetadata/dataを送り、subscription/id/versionを保持してACKする。Vueはraw本文/blank channelを準備しbackend readyの実応答後に一度だけ作者をrenderする。`data_json`は文字列のままiframeへ渡しu64をBigIntへ読む。
- `/display/static.html`と`/display/script.html`は別の固定CSP/opaque iframe。staticはmarked→DOMPurify→positive filter。scriptは任意コードでhard CPU/heap隔離を保証しない。
- Clientのlocal disclosureはface IDの寿命、body/RPC/portはid/versionの寿命。作者の版更新で利用者の開閉を変更しない。表示更新でTerminalPaneを作り直さない。
- focusはtrusted gestureだけengage、親DOMの実観測で無断focusを戻し同pane3回/60秒で閉鎖し5分cooldown。設定dialogは現version確認→一度mutation、known IDの結果だけ観測し不明な操作を再送しない。

## 処理フロー
```mermaid
sequenceDiagram
 participant E as Rust/Node SDK
 participant B as Broker/current Authority
 participant C as Vue Client
 participant F as opaque frame
 E->>B: display.set (current run/pane)
 B->>C: metadata (current subscription)
 C->>B: metadata ACK
 C->>B: authenticated raw content
 C->>F: blank channel handshake
 C->>B: display_frame ready
 B-->>C: actual ready reply
 C->>F: one render
 F->>C: action/data port
 C->>B: known operation ID / real connection grant
 B->>E: queued action
```

## リスク / 検証境界
子の単独契約でactual grant結合を代弁せず、親がcommitted別worktreeの恒久22smokeと全browserを実行する。新3E2Eは実Rust/Nodeプログラム→native server→servedVue→実作者→data/操作/再接続/設定解除/PTYを通す。

CLI/TUIの表示、浮き窓等の高度配置、残artifact/app/task/desktop routing、他OS、正式PSS/CPU/latencyは上位native workで未完了。rootが外部source・依存の照合を行い、独立レビューは家族内の結線と凍結ACを点検する。
