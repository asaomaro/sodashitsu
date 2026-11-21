# 構造設計 · 手動・自動で共有するRustプレビューヘルパー

## 依存の向き

図の矢印はRustクレートの依存を示す。

```mermaid
flowchart LR
  CLI["sodactl: 引数、ログイン、HTTP Upgrade、出力"]
  Helper["preview-helper: 割当て、Session、gateway、寿命"]
  Client["management-client: 管理WSの要求、照合、期限"]
  Types["protocol: 現行の型、上限、本文"]
  Fixture["独立したRust試験: 現行割当てとローカル上流"]
  CLI --> Helper
  CLI --> Client
  Helper --> Client
  Helper --> Types
  Client --> Types
  Fixture --> Helper
```

`management-client` はHTTP接続先を決めない。現行の `Socket::call_with_start` とwelcome確認を、upgrade済みで非ブロッキングに読書きできるtransportへ移す。 `sodactl` のHTTP upgradeは利用者の管理ログインと選択済み機器scopeを維持し、既存セッション・Origin・upgradeヘッダー検証から、ネイティブのWSを持つバイト入出力を作る。HTTP code／CLIの表示は呼出し側に留める。[調査 R2](research.md)

`preview-helper` は閉じたプレビュー操作を用意し、既存Socketか同じ契約の `Rpc` に一回ずつ渡す。現行の `Prepared / Active / Readiness` の検証、上流のストリームを閉じる順、有限のキューと期限は同じソースを使う。移動後もCLIのprofile、認証、stdin/outを内部で読まない。 `sodashitsu-server` の自動起動入口は後続。この作業でserverへの製品依存や公開APIは増やさない。[調査 R1・R2](research.md)

## 実行時の経路

手動CLIは同じ管理セッションのHTTPをupgradeし、共有 `Socket` を使う `Rpc` 実装へ渡す。独立したRust試験では、テスト専用の管理役が現在の割当てを返し、同じ `Rpc` 契約の接続を渡す。共有Socketの試験は別に実TCPの相手で本文と送出を観測する。

## 所有と状態

- 呼出し元が接続と一回の停止futureを提供する。共有入口は最初に現行 `Attached` と呼出し対象のUUIDを照合する。共有入口は検証済みの `Attached` を準備コールバックに一回渡し、実行の戻り値にはしない。不正・別の表示先・期限・開始後の確証なしでは通知しない。初回の割当て待ちでも停止futureを優先し、入口が所有する接続を閉じる。待っていたRPCは打ち切り、遅れた応答でSessionを始めない。
- 準備後に一つのControlが管理RPCを直列化する。Sessionが依頼IDとgatewayを持ち、各gatewayがCookie・認可・ナビゲーションとHTTP/WSの終了を所有する。開始前の未送出と結果不明を区別し、結果不明の呼出しを別接続へ送らない。現行の応答でactiveから外れた依頼だけを閉じる。接続・停止で終わる場合は全gatewayを閉じ、制御の終了を待ってから戻る。[設計](design.md)
- 初回通知の失敗時は呼出し元のエラーを返し、接続を閉じる。登録やリスナーは通知後のSession開始で生じる。停止、転送、期限が同時に起きる場合は現在のControlの順序付けを維持する。

## 試験の置き場所

- AC3。固定の実TCP上のWebSocket fixtureを、CLI側の実HTTP upgradeと、共通フレーム／ヘルパー側の操作試験で使う。CLI固有のCookieやOrigin・ヘッダーを観測する試験はCLIに残す。フレーム境界、保留キュー、Gatewayの物理リスナーと上流の試験を対応する共有クレートへ移す。移す試験の名前・条件とエラーの証拠を対応付ける。
- AC2。試験の管理役が割当て応答と管理経路の切断を制御し、Rustの呼出し元が停止futureとrunの終了を観測する。同じ試験のアプリTCP側が上流のEOF、ブラウザー役が元の待受ポートへの再接続拒否を観測する。呼出し元からの停止と管理経路の喪失は別々に行う。
- AC1・AC4。既存手動CLIの実Chrome／実SSHは `./scripts/smoke --preview-gateway` で実行する。別worktreeでは `./scripts/smoke --preview-helper-core` を使い、これに共有処理と管理接続の試験、手動CLIの確認を含める。境界のみを調べる試験には時刻を制御できるfixtureを使う。[受け入れ基準](requirements.md)
