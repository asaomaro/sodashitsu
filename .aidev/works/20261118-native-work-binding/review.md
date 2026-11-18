# 独立した工程点検

## 要件 R1

CHECK: ok
FINDINGS: 0

現行run・同じ会話・保存されたPJ、同一サーバーを範囲とする境界を確認した。

## 設計 R1

CHECK: findings
FINDINGS: 1
- [should] 親の報告済みと確定後の世代を要求する操作を区別する。 — 根拠: design.md:8–9 [conv:-]

setは報告済みとその世代、readは観測したどの報告状態でも世代を検証し、clearは現在runと記録revisionで片付けられるようにした。

## 設計 R2

CHECK: ok
FINDINGS: 0

読取・保存・解除で何を再確認し、未報告と終了時に何を返すかを再確認した。

## 構造設計 R1

CHECK: ok
FINDINGS: 0

操作入口、実run、プロジェクトと保存の所有境界を確認した。

## 作業計画 R1

CHECK: ok
FINDINGS: 0

5タスクの依存、対応する受け入れ条件、実行・保存・認証を観測する手順を確認した。

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

HTTP用の厳密な型、UUID、空と不一致の公開状態および上限を確認した。

### T2 R1

CHECK: ok
FINDINGS: 0

通常認証と実runから生成した証明を、親会話の世代とrunの生存で別々に検査する。実ブリッジの記録参照拒否と、枠・停止の既存処理との接続を確認した。

### T3 R1

CHECK: findings
FINDINGS: 2
- [must] 保存からの応答採用時にもターゲットの物理PJを照合する。 — 根拠: runtime/work_binding/transaction.rs [conv:-]
- [should] 応答採用時にも同じ要求期限を照合し、5秒を超えて成功を返す競合を防ぐ。 — 根拠: runtime/work_binding/transaction.rs [conv:-]

物理実体の証明を応答採用まで保持し、読取と保存後でディレクトリを再確認する。別実体に差し替わった後にboundを返さず、すでに確定した更新では結果確認を求める。最終応答の採用時に同じ期限、認証、現在の世代を照合する。

### T3 R2

CHECK: ok
FINDINGS: 0

保存後の物理実体の再照合、応答採用時の期限と、確定効果があり得るときの公開結果を確認した。

### T4 R1

CHECK: ok
FINDINGS: 0

通常認証、厳密なHTTP本体と固定エラー、結果未確認の応答と実ブリッジの拒否を確認した。

### T5 R1

CHECK: ok
FINDINGS: 0

既存モードと専用起動、新しい固定先の通常設定経路、再起動後の照合と解除の観測、利用手順を確認した。
