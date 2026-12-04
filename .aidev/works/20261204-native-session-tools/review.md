# 点検記録

## タスク点検ログ

- T1 R1 Terra medium: must1、should1（計2）。新しい明示ToDoの全項目が不正でも旧スナップショットへ戻ってしまうため、無関係な行と判読不能な最新操作を区別して旧一覧へ戻らないよう修正する。新toolswatchの同ID置換も既存タスク満杯でBusyになってしまうため、実際の所有と有界性を維持した置換の入場を修正する。いずれも未受入の新機能なので全guardの変異試験は追加しない。

- T1 R2 Terra medium: should1。R1の2件の修正を再点検し、新たに置換対象が完了通知queueへ移った場合も満杯時に拒否される分岐を指摘。rootが `can_insert` に同IDの待機通知を含め、既存の有界registry試験へ「tasks＋ready満杯でreadyの同IDを置換し、旧通知を除去する」状態を追加した。タスク点検の上限2回を守り、追加のtaskcheckラウンドを作らず、修正差分の独立再確認はfresh最終レビューへ渡す。最終レビュー前の未確認項目として保持する。

- T2 R1 Terra medium: must2/should2（計4）。Web失効時に旧一覧/ToDoが残る、保存・削除で確定拒否と結果不明を同じ表示へ潰す、TUI初期接続・未報告・不正watchで無言終了、TUI read保留中のEscapeがdirty確認を迂回する、を修正する。下書きだけは元対象として保持し、古い一覧・ToDoは無効化する。修正差分を再点検してから受け入れる。

- T2 R2 Terra medium: should1。R1の修正を点検し、未編集メモの削除後に結果不明/対象失効になるとdirtyでないため削除対象の控えが失われる分岐を指摘。送信済み変更の控えをdirtyとは別に保持する修正を行い、T3の実browser不明再照会で確認する。上限2回を守り、最終修正差分の独立再確認はfresh最終レビューへ渡す（T1のready置換修正と同様）。指摘0としては記録しない。

- cross R1 Terra medium: findings0。T1/T2とT3のDTO/入口/fixture/UI/私有環境・通常二入口・実DOM観測の契約だけを点検。task内の全再点検と実行は行っていない。

- cross R2 Terra medium: findings0。正式fixtureのrequired session入力2とHTTP/WS認証拒否3を分離した修正差分のみ再点検。固定製品pairは不変。

## fresh独立最終レビュー R1

Terra mediumの新contextでbase c9159def..359104b3、全13ACと正式v7証拠、指定した上限後の修正を確認。must1/should0/nit0。過去taskcheckの既修正指摘は加算しない。

- [must][conv:-] `crates/tui/src/view/tab/session_tools.rs:595` — 保存/削除のserver `outcome_unknown` を通常のRejectedとして扱い、draft.unknownを立てず再保存可能にする。接続失効がpending mutation応答に先行する場合も、retireだけでpending応答を破棄し不明を明示しない。同じAC4の成否分類・控え保持の欠陥として、明示不明と失効中mutationをUnknownにし、元内容を保持・明示再照合/採用まで再送を防ぐ。対応: f4f0f8d1で修正。R2で解消を確認。

## 修正差分の独立再レビュー R2

同じ独立Terra mediumが359104b3..f4f0f8d1と赤/green/正式v8の証拠を点検。R1 must1は解消、追加must0/should0/nit0。server不明・通信不明・pending失効、旧一覧無効化・fresh読取前の採用禁止・読取だけで控えを置換しないこと、未編集DELETE保持を確認。現在の未解消指摘0。rootも要件/価値/規約と全13AC、移行・互換コードがないことを確認した。
