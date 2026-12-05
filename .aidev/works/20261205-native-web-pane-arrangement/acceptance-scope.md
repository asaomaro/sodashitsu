# 受入範囲 — Webの同タブ内の端末配置

Linuxローカル通常Webの入替え・上下左右への移動・相手を閉じる明示置換を扱う。既存Rust/TUIの計画/所有/停止/保存と既存screen readを使い、normal HTTP公開とVueを結線した。新たな配置domainやrenderer基盤、旧互換は追加していない。

10AC、Rust3/Web191/browser4の198 unique。最終製品e2d2ccc8、fixture43c03051、固定candidate-v3。再接続中のchecking固定とfocus復帰の実REDを保存してから修正し、正式R1の影響外1件・R2の2件・R3の1件で合格を揃えた。途中の失敗・型修正・fixture修正はtest-result.mdに区別した。

同ページ/同loginの操作記録、通常保存からの配置復元を確認した。再起動した旧プロセスへ再接続せず、停止時は現在runの識別子を保持して停止状態を示す。他OS、遠隔、実OS IME、ラベルdrag、ページ再読み込みを越える操作記録は対象外。

固定T13.03.other-controls全体の受入は未完了で、重み/基準/段階statusを変更しない。次の監査対象は実在するWebのworkspace命名・順・手動group等。固定TSに任意work binding GUIの呼出しは見当たらず、その新設を残件とみなさない。root一次調査の詳細はprivate next-scope-audit.md。

fresh独立最終レビューはMUST0/SHOULD0/NIT0。修正再レビューも含め対象範囲で受入可と確認した。
