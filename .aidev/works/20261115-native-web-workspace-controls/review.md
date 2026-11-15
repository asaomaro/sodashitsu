# レビュー

## タスク点検ログ
- T1 R1: 指摘0件。typed current構造操作/応答・epoch・単発通信・budgetを点検。72unit/typecheck成功。
- T2 R1 must1: add/splitのHTTP成功reply保留中に他clientが新paneを削除すると、status404後にselectedが消えたIDのままになり空表示へ残る。reply/state順序差を考慮して選択を修復する（App.vue choose/confirm/items watch）。[conv:-]
- T2 R2: 指摘0件。消えた成功対象の選択修復とlate成功/別focus抑止、各fix-only負対照/完全復元/positiveを再点検。
- T3検証で検出: 非同期form error後にbodyへfocusが落ちた。確定元capture/同じ開いたmodal内の復帰を追加、fix-only負対照→exact復元→再build positive成功。T2 max2後の修正なのでcross/fresh finalへ再点検を渡す。[conv:-]
- cross R1: 指摘0件。typed client/Root accepted promise・focus/Terminal blocked・autoFocus/ARIAとdocs・実試験を横断し、T3で追加したform error修正の再点検も完了。
