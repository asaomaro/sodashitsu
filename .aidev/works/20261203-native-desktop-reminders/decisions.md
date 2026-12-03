# 決定記録

## D1: 端末別の一回予約から届いた知らせの確認までを一つのfull workで扱う

- 背景: 利用者から全Rust移行をaidevで自律継続し、利用単位で分割・各task commit/push・最終review/strict後に履歴を保ってmainへ統合する指示。表示配置はmain `0368d066`へ着地済みで、親台帳T10.01.reminderは未受入。charterは存在しない。
- 決定: Linuxのデスクトップアシスタントで、この端末の一回予約、到着した知らせの表示と確認済み保存を一つのworkとする。既存ローカル音声が利用可能で明示的に有効な場合のモデル不要の告知も事前調査する。状態・認証・時刻・native UI・音声と複数所有者を跨ぐのでfull/autonomous。
- 理由 / 代替案: API・保存・GUIを別workに細分化せず、元のTypeScript利用経路と現在Rust部品を一次照合して連結する。一般の予約や会話の代替・Nodeからの移行処理・旧形式の受理・全音声設定や全キャラクター動作の拡張をこのworkの目的にしない。
- 影響: 上流の文書はSol medium、実装/テストと独立内部点検はTerra medium、rootが一次資料照合・実行・ゲート/台帳・Gitを所有する。reqの後はresearchを挟み、デスクトップ識別子とログイン権限の違い、既存予約・通知・音声の再利用範囲を調べる。各task commit/push、committed外部worktreeの正式smoke、fresh finalと修正再review、strict後の履歴保持main merge/pushを続け、leaf deliverで停止しない。
