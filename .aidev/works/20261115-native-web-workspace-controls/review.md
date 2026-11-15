# レビュー

## タスク点検ログ
- T1 R1: 指摘0件。typed current構造操作/応答・epoch・単発通信・budgetを点検。72unit/typecheck成功。
- T2 R1 must1: add/splitのHTTP成功reply保留中に他clientが新paneを削除すると、status404後にselectedが消えたIDのままになり空表示へ残る。reply/state順序差を考慮して選択を修復する（App.vue choose/confirm/items watch）。[conv:-]
- T2 R2: 指摘0件。消えた成功対象の選択修復とlate成功/別focus抑止、各fix-only負対照/完全復元/positiveを再点検。
