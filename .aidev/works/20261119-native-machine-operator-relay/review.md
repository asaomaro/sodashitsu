# 点検記録 — 別マシンの拡張起動依頼の受け渡し

## タスク点検ログ

### T1

CHECK: ok
FINDINGS: 0

一回の引受、同じ物理Actor、期限、本文の回収、現在のプロジェクト、公開一覧とSDKを確認した。最初の開発検証では同じインスタンス用の抽象Unixアドレスに二重bindしたため、試験フィクスチャの一件だけが失敗した。同じlistenerに別々の実socketを接続する修正と、物理PJ確認の中に物理Actorを閉じる追加試験を独立再点検し、残指摘は0件。関連Rust38件とNode12件を確認した。実SDKの外部実行2件は配布段階で実行する。[開発中の失敗](coding-test-r1.log)

### T2

CHECK: ok
FINDINGS: 0

実Bの専用受け口を能力広告と同時に有効にした。実Helloと実ブリッジで、専用経由の型付き応答、通常HTTPと公開側からの404、監視Roleの拒否、通常の200、過大本文と重複項目の拒否を確認した。ブリッジRust62件、マシン47件とタスク45件が通過した。

### T3

CHECK: ok
FINDINGS: 0

実Aと実Bで、Aの通常HTTP一覧、同じログインの実WebSocketが必要な内部引受、通常の中継から専用パスの拒否、物理接続の選択と失効を確認した。WebSocketの終了後は送信前、Bの体を読んだ後の切断は確認不能、Bの正式な拒否は確認済みとして区別した。

### T4

開発プロファイルで実OpenSSH、操作元の実HTTP、接続先の実Rust SDKと実Node SDKを結合した。4件と1件のページ、64 KiBの固定原文、4物理接続、別Actorと同じrealmからの旧引受の照合拒否、物理PJの置換を確認した。既存のネイティブstdioと通常HTTPの起動確認も成功した。負対照では物理Actorの比較だけを外すと、同じ引受値を渡した別Actorが拒否されず試験が失敗した。[負対照の実出力](negative-claim-actor.log)

### cross

CHECK: ok
FINDINGS: 0

引受の所有者、旧Actorの失効、専用経路の広告、Aでの資格照合と送信境界、実OpenSSH・両SDKの証跡を横断した。

### T5

CHECK: ok
FINDINGS: 0

相手のCloseにClosedを返し、ローカルの所有がまだ終わらない間は同じチャネルへ新しいCloseを発行しない。送信開始済みで交差したCloseは両側の応答を引き続き待つ。負対照と修正後のRust63件、既存の実OpenSSH経路のテストを確認した。

## R1 — 独立最終レビュー

CHECK: findings
FINDINGS: 1

- [should] AC4の切断試験は読み取りのListに対するもの。引受の確定後に応答を失うことと、実際に引受が再送されないことを観測し、検証記録の範囲を合わせる。根拠 crates/server/src/runtime/machines/scope/tests.rs:217 と test-result.md のAC4 [conv:-]

### T6

CHECK: ok
FINDINGS: 0

実Aの内部クライアントと実WebSocketで、一件目の確定時の指示と照合を実Bから受け取った。二件目ではBの記録がclaimedとなりBに本文が残らない時点で、返答を保留したまま旧物理接続を閉じた。Aは確認不能を返し、同じrealmを新しい回線で開き直して一覧を確認しても、Bが受けた引受は一件のままだった。試験用の観測と待機が本番に入らないことを独立点検した。対象Rust2件が通過した。
