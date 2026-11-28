# 決定記録

## D1: 現行端末契約をvendor単体試験から確認できる状態を一つのworkで整える

- 背景: 全Rust移行をaidevで自律継続し、タスクごとlocal commit、途中pushなしという利用者指示。Kitty画像の受け入れ時に、以前から失敗するOSC 6件とタイトルstack 1件を実物で確認してbacklogへ記録した。statusで未着手2件・inflight 0と確認した。charter.mdは存在しない。
- 決定: 二つのbacklog項目をまとめてfull/autonomousで扱う。通常VT/OSCと有界資源の現行契約に照らし、単体試験が正しい状態を確認できるようにする。単に期待値を実出力へ合わせたり、skip/削除で失敗を隠さない。
- 理由 / 代替案: 共有parser/端末の期待の妥当性を照合するためfull。2ファイル程度の題材でも失敗1件ごとのworkには分割しない。必要な調査/上流はSol medium、実装・検証・内部点検はTerra medium、原典と固定TypeScriptの事実照合と承認/台帳/commitはrootが担う。
- 影響: 既存release targetと固定依存でvendor試験をまとめて実行し、普通の製品source変更が必要かを先に判断する。対象がtestだけなら全server/Webの重複buildを避け、同じ配布物が起動することを外部worktreeから確認する。元repo/稼働stateは触らず、移行/旧互換は追加しない。全Rust移行が終わるまでpush/PRせず、leaf deliver後も次へ進む。
