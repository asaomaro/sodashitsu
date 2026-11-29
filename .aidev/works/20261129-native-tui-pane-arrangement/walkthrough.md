# レビューガイド: 同じタブのペイン配置

Linuxの通常TUIで、実行中の端末を保ったまま位置と境界を変える。置換だけは確認した相手を終了する。別tab／workspace移動は後続で扱う。

- [domain木編集](../../../crates/domain/src/operations.rs): 同じ葉を入れ替え、移動元を畳んで相手の辺へ挿入する。新split UUIDは元の全IDと衝突しない。置換のremovedは相手だけ。公開EditのJSONには内部三操作を開放しない。
- [アクターの観測](../../../crates/server/src/runtime/panes/pane_arrangement.rs): beforeに完全なtab、保存focus、同tab全slotを束縛し、元の編集接続IDもhashへ含める。非表示run交代もPrepare／Apply／Verifyで拒否する。
- [候補の照合](../../../crates/tui/src/connection/tab.rs): 元画面の採取ではsettledを要求し、未描画候補では構造・runだけを比較する。期待値を候補の値で作り直さない。候補の同じWSを二度のVerifyまで保つ。
- [TUI制御](../../../crates/tui/src/view/tab/pane_arrangement.rs): 取消／確実な拒否はbefore、成功／不明は予定afterへ照合する。Applyは一回だけ。描画・元runのACK、最終Verify、再描画のFrameWitnessを確認してからpendingを外す。
- [物理入力](../../../crates/tui/src/view/tab.rs): pending中も貼り付け境界を追い、通常actionを破棄しQuitだけ通す。停止選択はactiveとは別に保ち、利用者がlive端末を選ぶまでナビゲーションだけを許す。

[構造と処理順](architecture.md)、[実行と負対照](test-result.md)、[正式外部worktreeスモーク](evidence/formal-smoke.json)を参照。147件のRust試験と20のTTY利用入口を区別し、再実行をuniqueへ加算していない。
