# 設計 — 別マシン起動依頼の専用通信契約

## 依拠する既存の事実

- crates/machines/src/control.rs の ChannelKind は制御のOpenが使う専用種別。service.rs がCAPABILITIESから現在使える能力を広告する。
- crates/tasks/src/extension_operator.rs の Summary と page は現行依頼の表示項目と4件ごとの上限を定め、codec.rs が厳密JSONの読み取りとキーとバイト数を管理する。
- crates/protocol/src/pane_invocation.rs の Capability は32バイトの値を64桁の小文字hexで表現する。目的ごとに別の型で持てる。

## ブリッジと固定の入口

Openの種別に `operator-requests` を追加する。`operator-requests-v1` は受け口と専用リレーを実装してから実際の能力広告に加える。この工程では現行の広告と、現在の通常HTTP・端末・監視の許可リストを維持する。後続の内部処理は固定の `/api/v1/internal/work/extension-operator-requests` へPOSTする。

外側には既存の36バイトのヘッダーと、Open制御のペイロード4 KiB、Dataペイロード16 KiBの上限を使う。最大416 KiBの引受応答は既存のストリームで複数のDataフレームに分かれる。UTF-8の途中でもフレームを分割できる。HTTP本文を読み取る段階で動作別の総バイト数を制限し、集めた本文全体をUTF-8と厳密JSONとして解釈する。

## リクエストと結果

厳密な対象IDには既存の完全UUIDを使う。リクエストの上限は4KiBとする。JSONの `action` は以下のいずれかとし、示した欄だけを受け取る。

| action | リクエスト | 成功応答 |
| --- | --- | --- |
| list | workspace_id、任意のafter_request_id | 現在の公開SummaryをID順に最大4件と、次のカーソル。応答上限64KiB |
| claim | workspace_id、request_id | 同じworkspaceとIDで、引受直前のpendingのSummary、指示本文、引受値 |
| check | workspace_id、request_id、claim | 照合したworkspaceとID |

応答は `action` と対象を対応させる。列挙のすべての行のworkspaceと順を照合し、カーソルがあれば最後の行と一致することを確かめる。claimはBの拡張が受理した時点の初期指示を、最大64KiBのUTF-8の空白のみでない本文として運ぶ。NULは拒否する。claimの応答はJSONエスケープの最大6倍と表示項目を含む416KiBまで。checkは4KiB。未知項目、重複、位置配列、異なる対象・動作、一覧に混入した本文と引受値を拒否する。

32バイトの引受値を専用の `Claim` 型に持つ。診断に本文と値を表示しない。型の変換とサイズの検査までをコアが行う。サーバーの後続処理がBの物理Actorと現行依頼、所有資格、期限の認証と再照合を行う。

## 基準

- AC1 一覧の対象、順、カーソル、上限、公開欄。
- AC2 承認と照合の要求、本文と引受値、同じ対象への対応。
- AC3 専用チャネル、広告、診断の境界。
- AC4 受け入れるJSONの形とバイト上限。
- AC5 配布用検証、後続へ渡す操作と証拠。
