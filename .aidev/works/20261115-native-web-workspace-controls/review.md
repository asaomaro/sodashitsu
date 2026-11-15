# レビュー

## タスク点検ログ
- T1 R1: 指摘0件。typed current構造操作/応答・epoch・単発通信・budgetを点検。72unit/typecheck成功。
- T2 R1 must1: add/splitのHTTP成功reply保留中に他clientが新paneを削除すると、status404後にselectedが消えたIDのままになり空表示へ残る。reply/state順序差を考慮して選択を修復する（App.vue choose/confirm/items watch）。[conv:-]
- T2 R2: 指摘0件。消えた成功対象の選択修復とlate成功/別focus抑止、各fix-only負対照/完全復元/positiveを再点検。
- T3検証で検出: 非同期form error後にbodyへfocusが落ちた。確定元capture/同じ開いたmodal内の復帰を追加、fix-only負対照→exact復元→再build positive成功。T2 max2後の修正なのでcross/fresh finalへ再点検を渡す。[conv:-]
- cross R1: 指摘0件。typed client/Root accepted promise・focus/Terminal blocked・autoFocus/ARIAとdocs・実試験を横断し、T3で追加したform error修正の再点検も完了。

## 最終独立レビュー R1
CHECK: findings
FINDINGS: 1
- [must] close_tabの確認を開いてから他clientが同tabを分割すると、capture済みの「1端末」のまま新しい2端末を終了する。実browserでtab2端末表示後も確認1端末のままworkspace全体が消えることを再現。確認した対象集合を照合し、変化時は終了せず確認更新/再確定を要求する。— 根拠: web/src/App.vue close target capture/confirm/確認文 [conv:-]
- T1 R2: 指摘0件。必須nullable close集合、domain比較/Conflict、Hub IO前照合/queue、型/WS refresh/予算と追加試験を独立点検。Root UIはcross R2/final R2へ。
- cross R2: 指摘0件。R1修正のtyped集合→Root capture/既知拒否・409 refresh→domain→actor IO前照合、およびnative closeイベントの再open所有を再点検。

## 最終独立レビュー R2
CHECK: ok
FINDINGS: 0

R1の確認集合保護をRust/Rootまで再点検し、今回追加したnative closeイベント所有と試験を確認。work合計must1/should0/nit0（taskcheck指摘は別）。人間レビュー未実施。
