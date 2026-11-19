# 設計 — 追加指示の物理接続と引き渡し

## 既存の境界

Bの `runtime/tasks/operator/machine.rs::transfer_operator` はActorと引受ダイジェスト、依頼の物理PJ、現行アプリを検査して状態を変更する。起動成功は `Record.activation` のAの実行先に固定される。Bの追加指示を受付する `operator/prompt.rs` は、元の拡張とこのActorが現行であるときだけ本文とIDを台帳に保持する。

## 専用要求

既存の `operator-requests` に、同じworkspace、requestとclaim、および確定済みAのrunを持つ追加指示の取得を加える。実行先と引受の比べ方は既存の型を使う。新しい通常HTTPを設けず、既存のRelayで同じ通常ログインと物理Pinを検査する経路を使う。

要求は `action: "take_prompt"`、`workspace_id`、`request_id`、`claim`、`run_id` の5欄。値は元の起動依頼と現在の引受、Aが既に通知した実行のIDから得る。応答は同じ `action`、`workspace_id`、`request_id`、`run_id` と、必須の `instruction` の5欄。保留が無い場合の `instruction` は `null`。保留がある場合は `instruction_id` と `text` の2欄のオブジェクト。対象3つが要求と完全一致したときだけ応答を使用する。本文は `machine_operator::Instruction` の64 KiB上限、本文の最大JSON展開も既存のClaimと同じ上限。ほかの応答型や対象のずれは不正。本文・引受・内部の実行先は診断から伏せる。

## 一度の確定

Bの現在の対象と物理PJを確認してから、台帳の待機中の一件を一度だけ `delivering` に進め、その場で本文を応答の所有者へ移す。別Actor、違う引受やrun、作業先の失効、再接続は拒否する。同じActorの次の明示取得は本文なし。返信を失っても同じ本文を再確保しない。元の拡張は `queued` と `delivering` を照会できる。実入力結果の意味は後続のAの実行で確定する。

## 検証

実Bの元アプリが発行した受付から専用要求を送り、元の本文、二回目の空の結果、別のActorとrun、公用経路、PJ失効、返信喪失の一回の確定を分けて観測する。固定の本文をSDKへ返さない。

## 受け入れ基準との対応

- AC1 専用チャネルと現行Actor、元の引受・物理PJとAのrun。
- AC2 Bの所有を一度だけ移し、元のスナップショットを相関した応答で渡す。
- AC3 元の公開SDKに受付と引渡し状態を返し、本文と引受値を公開しない。
- AC4 実SSHで本文・喪失・再接続、通常経路を個別に観測する。
