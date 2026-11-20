# タスク — 接続先の担当用コマンドの受付・照会・停止

- [x] T1: 端末専用の開始・照会・停止と応答のRust文書型を作る。
  依存: なし
  AC: AC1, AC2, AC3
  対象: `crates/tasks/src/machine_operator/project_exec.rs` と `machine_operator.rs`。
  点検: scopeと実行ID、開始時だけの入力、出力の各論理上限とJSON上限、状態ごとの応答欄を絞る。
  検証: 完全なID、最大値・複数バイト、相対位置・余分な欄・重複欄、取り違えた応答、最悪のJSONエスケープ。
- [x] T2: 保持済み依頼、固定PJと直前認可から非対話実行へ結線する。
  依存: T1
  AC: AC1, AC2, AC3
  対象: `runtime/project_exec` と `runtime/tasks/operator/machine`、仕事の終了を持つ `runtime/tasks/owner.rs`。
  点検: 起動を一度しか予約しない。起動直前の認可、受付と結果の境界、キャンセル後も回収まで待つ。状態とメモリの上限、終了時の所有。
  検証: 同時開始、取り違えた入力、未受付の枠不足、期限と回収、観測なし開始、起動直前の失効で子が作られず、実行後の停止で回収まで枠を保持することと、サーバー終了時の回収。依頼のID上限16件で新規を拒否し同一IDを扱うこと、全体の結果詳細16件を超えても既知IDは再実行せず、同一開始・照会・停止は保持期限切れ、変更した開始は衝突すること。
- [x] T3: 既存のOperatorRequests端末チャネルに専用入口を登録する。
  依存: T2
  AC: AC1, AC2, AC3
  対象: `runtime/bridge/dispatch.rs` と `runtime/bridge/dispatch/operator.rs`。
  点検: 認可の再照合と方法・経路の専用性、要求の期限・上限、応答の公開前確認。
  検証: 端末Actorの失効、別の種類のチャネル、一般HTTP、別run、scope不一致、専用経路での誤ったHTTPメソッド、開始・照会・停止の異常JSONと本文上限、受付後の個別チャネル消失。
- [x] T4: 実OpenSSHの専用チャネルとBの実シェルで開始・照会・停止を確認する。
  依存: T3
  AC: AC1, AC2, AC3, AC4
  対象: `scripts/smoke_machine_operator_project_exec.py`。
  点検: 横断点検に含める。
  検証: B側CWDと両出力、開始応答を失った後に同じ端末Actor・物理回線の別HTTPチャネルから照会し、起動が一回だったことを確かめる。別に物理回線を終了し、停止と失効後の再開・照会拒否を確かめる。状態、終了値、明示停止、直接の子の回収と枠。
