# タスク · 現行の実エンジン入力欄

- [x] T1: 既存の画面解析に実Claude CodeとCodexの現行の空の入力欄を加える。
  対象: crates/agent-observation/src/{screen,detect}.rs と detect/tests.rs。
  依存: なし
  AC: AC1, AC2, AC3
  点検: 既存の除外規則、カーソル、装飾、観測制限、処理量を独立点検する。
  検証: 実VTを使い、両エンジンの旧短形と現行UI、Codexの警告あり・なしで画面由来のIdleを確認する。dimのない同一文字、別カーソル、認証、権限待ち、作業中、別フッターでは画面由来のIdleを出さない。観測の既存試験で前面取得の失敗・交代、画面世代、UUIDと取得上限も再確認する。
- [x] T2: 現行の実エンジンと通常のAPIを用いる観測を実OpenSSHの試験に加える。
  対象: scripts/smoke_machine_operator_real_input.py と scripts/smoke。
  依存: T1
  AC: AC1, AC2, AC3
  検証: 両SDKと両エンジンの四組の実runを通常のAログインから照合する。workspace、pane、runと種類が一致し、前面の空欄がidleとscreen_idleを返し、公式報告がunreportedであることを確認する。同じrunへ手入力した画面を確かめ、通常の観測がidle以外を返し、モデルにドラフトが送られないことを確認する。両モードは各runの専用HOMEとループバックモデルを使う。画面試験では待機フックを登録せず、従来の追加入力と手入力の回帰は従来の報告設定で再確認する。

- [x] T3: 初回応答を端末で確認してから空欄を観測し、負対照の生出力を記録する。
  対象: scripts/smoke_machine_operator_real_input.py とこのworkの検証記録。
  依存: T2
  AC: AC1, AC2
  検証: すべての実runでループバックモデルの初回応答マーカーが同じ端末内に現れた後で空欄を観測する。装飾と空白の負対照を対象の現行テストで再実行し、生出力を添付する。
