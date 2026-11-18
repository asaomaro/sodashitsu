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

### cross R1

CHECK: ok
FINDINGS: 0

入力、通常資格と現在run・親会話、物理PJと実書込、公開する結果、実起動とブリッジの間で、照合条件が維持されることを確認した。

### T6 R1

CHECK: findings
FINDINGS: 2
- [should] 非対応の新規固定と保存済みのreadを区別し、HTTPを検証する。 — 根拠: docs/work-binding.md [conv:-]
- [should] 検証領域にファイルハンドルが必要であり、TMPDIRを指定できることを説明し、試験開始時に判定する。 — 根拠: runtime/work_binding/tests.rs [conv:-]

通常の実HTTP試験で、非対応領域へのsetはwork_unsupported、既存の固定を照会するreadはstaleになることを確認する。各作業先試験の準備時に実ファイルのハンドルを取り、取得できないときのTMPDIR指定を表示する。利用手順に検証領域と状態ごとの扱いを記録した。

### T6 R2

CHECK: ok
FINDINGS: 0

ディレクトリFDのファイルハンドルと、同じinodeでの再作成、例外時の公開情報、対応する一時領域と実HTTPの両状態を確認した。

### cross R2

CHECK: ok
FINDINGS: 0

保存するハンドルと現在の実体の照合を追跡した。非対応時のHTTP応答と既存ファイル操作の境界を確認した。

## 最終独立レビュー R1

CHECK: findings
FINDINGS: 2
- [should] 保存を実際に止めている間に、別PTYの入出力を観測する。 — 根拠: architecture.md:18、runtime/work_binding/tests.rs [conv:-]
- [should] 非対応の保存済み読取を、独立してstaleになる比較条件から分けて観測する。 — 根拠: runtime/http/work/binding_tests.rs [conv:-]

製品コードの追加不具合は観測されなかった。切断と終了時の実処理回収、実作業先の保存失敗も受け入れ条件に沿って補強する。

### T7 R1

CHECK: findings
FINDINGS: 1
- [should] Shutdownの試験者自身がleaseを所有しない状態で、回収中の停止が完了しないことを観測する。 — 根拠: runtime/work_binding/tests.rs [conv:-]

停止試験はテスト側に強参照を保持せず、gateを閉じたまま停止要求が待機する実時間と、別サーバー起動の実lease拒否を確認する。

### T7 R2

CHECK: ok
FINDINGS: 0

強参照を保持しない停止試験、別PTYの実入力と描画、TCP切断、rename競合、非対応領域の保存済み照会を確認した。横断点検は規定の2巡を完了しているため、追加検証の受け入れは最終独立レビューR2でも照合する。

## 最終独立レビュー R2

CHECK: ok
FINDINGS: 0

別PTYの入力と描画、比較条件を独立させた非対応領域の照会を確認した。実TCP切断、rename競合、終了待ちのleaseと再起動後の内容を追加で照合した。負対照は狙った条件で失敗した。隔離ビルドのログのハッシュが記録と一致した。
