# 調査 — 接続先の担当用コマンドの受付・照会・停止

## 実装アンカー

- Bの端末Actorはブリッジの役割・ローカルOS peer・ランタイムと認証セッションを束縛する。 `Actor::current` はこれらを毎回見る。個別HTTPを閉じても同じ端末Actorが使える。リンクをdetachするとそのActorを閉じ、再接続ではActorを作り直す。 [端末の実体](../../../crates/server/src/runtime/bridge/realm.rs) [専用チャネルの外側の許可表](../../../crates/server/src/runtime/bridge/dispatch.rs)
- Bの既存ProjectAccessは元依頼ID・workspace・run・claimから固定PJを選び、公開の直前でも依頼が現行で同じ物理PJであることを確認できる。既存編集の保存は受付と物理終了を分け、個別の応答を読まず切っても同じ端末Actorの別チャネルで結果を確認できる。 [プロジェクト確認](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs) [専用保存](../../../crates/server/src/runtime/tasks/operator/machine/project_edit.rs)
- Tasksの所有者は文書の変更と100msのスイープに応じてrun、Actor、期限を退役させる。終了時は元依頼と作業キューを停止し、既存ファイルIOが終了するまで待つ。実行の停止権と物理回収をこの終了経路へ加えられる。 [所有者](../../../crates/server/src/runtime/tasks/owner.rs) [依頼の退役](../../../crates/server/src/runtime/tasks/operator.rs) [Actorの退役](../../../crates/server/src/runtime/tasks/operator/machine.rs)
- 現行のLinux非対話実行基盤は相対位置をFDで照合し、二つの専用枠、最大300秒、標準入出力、最初の停止理由、直接の子の回収と回収未確認時の受付停止を管理する。Bの端末受付の作業では起動直前の権限確認と、所有を移さず停止を伝えられる参照が必要になる。 [実行基盤](../../../crates/server/src/runtime/project_exec/broker.rs)
- Bの実OpenSSH検証はRustとNode.jsの拡張から依頼を起こし、端末Actorの同じ回線上の専用チャネルからscopeを取得できる。プロジェクトの差し替え、公開経路と汎用経路、別Actorを既に検査している。 [実Gitの試験](../../../scripts/smoke_machine_operator_project_git_status.py) [端末の起動確定と専用編集の試験](../../../scripts/smoke_machine_operator_project_edit.py)

## 実装時の注意

- 個別のHTTPが応答を返す前に閉じても、同じ開始IDの状態を引き継ぐ。元の端末Actorが閉じた後と、別のActorで同じ文字列のIDを送る場合は権限がない。
- 出力は生バイト各64 KiBでも、UTF-8置換で各3倍に拡大する場合があり、JSONの制御文字エスケープでも増加する。実行枠と応答・保存の上限は独立して明示する。
- 物理回収の証拠や以前の開始を消して受付上限を空ける場合に、同じIDが再実行可能になる状態を作らない。元依頼の退役と物理実行の終了は別の境界として扱う。
