# 構造: native Sodashitsu

## 概要
本体は現行native仕様のみ。domain/protocolのpure型、所有を持つserver、OS/process/保存adapter、client/UIの依存を分離する。旧Nodeとのbridge/reader/quirk adapterを置かない。

```mermaid
flowchart TB
  CLI[CLI / TUI] --> API[current HTTP / WS / frames]
  Vue[Vue / WebView] --> API
  Desktop[native desktop / media] --> API
  API --> Server[server / auth / routing / domain owner]
  Server --> Domain[native domain / UUID / typed schema]
  Server --> PTY[PTY / native terminal]
  Server --> Store[bounded persistence / ownership]
  Server --> Ext[extension host / current NDJSON]
  Ext --> Node[Node JS entry]
  Ext --> Native[Rust native entry]
  Desktop --> Python[Python synthesis]
```

## nativeデータ境界
- domain: current schema version、UUID、typed workspace/tab/pane/layout/agent。read/writeは同じ型、unknown version/旧shapeは拒否。通常のmissing stateだけ初期値を作る。
- auth: current typed record、epoch ms、生成32byte bearerのverifier。actorが受理済意図を所有し、fast確認と保存awaitを分ける。reset/logoutの通知leaseはqueued/active/cancelまで保持、Receiver drainとadmissionをfenceする。
- protocol: UTF8/standard serde JSON。single current envelope/frame、UUID/明示limits、typed validation。ECMAScript数値/文字列/順序の再現を持たない。
- extension: current config/manifestとNode/native entry。承認digest/scope/数値時刻/保存、bounded pumpと子回収。raw command Legacy分岐は削除。
- terminal: native alacritty/vteとcompact Cell16byte。owner/replicaの応答責任とbounded出力を維持し、byte streamを継続処理する。xterm width profileと旧挙動再現を削除する。

## 実装分割
本workは全製品の親/統合受入であり巨大な単一codingへ入らない。各行は独立aidev workとして受入し、状態表にlinkする。

| 段階 | 担当 | producer→consumer |
|---|---|---|
| N0a | native state/auth cleanup | typed domain/auth→server |
| N0b | native protocol/extension cleanup | JSON/envelope/entry→host/clients |
| N0c | native terminal/old oracle cleanup | byte state/response→PTY/UI、旧tools/compat全参照解除 |
| N1 | server起動・state/auth/persist・HTTP/WS read-only | 起動ready/completion→clients |
| N2 | live PTY/端末・mutation/保存・再接続 | pane owner/state→Vue/CLI/TUI |
| N3a (T6) | Vue current API基盤/端末・構造操作 | N2 current DTO/frame→基盤画面 |
| N4 | extension services/package | approved registry/entry→live host/配布 |
| N5 | workspace/Git/agent/graph/usage/schedules/remote services | domain events/operations→clients |
| N6 | CLI/TUI | current API→端末利用 |
| N7 | native desktop/media/Python | current API→OS UIと入出力 |
| N3b (T13) | 残Vue機能/全体UI受入 | N4/N5/N6/N7の機能provider→全Vue導線 |
| N8 | OS実機/性能/配布/通常更新 | N3bを含む全成果物→利用者 |

N3aの基盤完成と全Vue機能完成を分ける。forms/display/全設定等を提供するサービスとCLI/OS側が先行し、残UIと画面間の結合をN3bで仕上げる。N7はN3a/N5を使ってnative/OS providerを実装し、全Vue完成待ちにしない。N8/最終統合はN3bを必須とする。

N0a〜cはAPIの旧adapterを一時的に残さず、依存するconsumerも同じwork内で直接新APIへ変更する。大きいN5は機能単位、N7はwindow/media単位へさらに独立workとして割る。file数が数十を超える範囲を一つのleafへまとめない。

## 所有と結合
serverが唯一のdomain/PTY所有者。client closeはPTY終了と区別する。accepted write/commandはcaller取消で捨てず、取消/不明/確定を型で分ける。permission/scope/versionを副作用の直前に確認する。Node拡張も任意コードなのでOS sandboxと表現しない。startupのreadyは初期化/restore/必須保存のCompletion後だけ。healthだけで初期化完了と解釈しない。

## 検証と履歴
leafごとにnative正負試験、壊れやすいtaskだけ独立taskcheck、全leafでfresh final review。全体testの重複は避け、結合は親で確認する。rootが依存/原典を照合し、独立contextは内部整合/差分点検のみ。旧移行workのcommit/記録を履歴として保持し、現行treeの互換code/受入script/旧docs参照を除去する。性能比較Nodeは隔離benchmark対象だけで本体依存にしない。
