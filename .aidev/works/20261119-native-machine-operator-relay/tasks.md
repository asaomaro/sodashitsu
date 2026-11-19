# 作業計画 — 別マシンの拡張起動依頼の受け渡し

- [x] T1: Bの実Actorと物理PJに引受を固定する。
  対象: runtime/tasks/operator、bridge/realmとpeer、実行状態とSDK。
  依存: なし
  AC: AC1, AC2, AC3, AC4
  点検: 一件性、同じActor、waitと所有、期限、本文の回収、現在のプロジェクト。
  検証: 二件同時、再接続、並行取消、置換、拡張の失効、現行SDKから状態を照会。
- [x] T2: Bの専用受け口と専用チャネルの広告を有効にする。
  対象: runtime/bridge、専用ルーターと実ブリッジ試験。
  依存: T1
  AC: AC2, AC3, AC4, AC5
  点検: 通常と専用の入口、末端のActor検査、能力広告と実際の受け口。
  検証: 通常の公開HTTP、通常ブリッジ、専用チャネル、誤パスと期限切れ。
- [x] T3: Aの通常一覧と後続の承認用内部クライアントを結ぶ。
  対象: runtime/machines、runtime/http/work、実接続試験。
  依存: T2
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 通常と専用の入口、末端のActor検査、Aの普通セッションとScope、送信前と後の分類。
  検証: 認証済一覧、関連しない通常画面と物理接続、禁止された公開URI、途中切断。
- [x] T4: 実A/Bと配布用検証をつなぎ、後続の起動契約を記録する。
  対象: docs、scripts/smoke、実OpenSSHと実A/Bの統合。
  依存: T2, T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 全体点検。
  検証: 隔離配布、作業先、実SDK、実接続と失効、負対照、独立最終レビュー。
- [x] T5: 相手からCloseを受けたチャネルの二重終了を防ぐ。
  対象: runtime/bridge/mux/driver.rs、通常のSSH回帰と配布確認。
  依存: T1, T2, T3, T4
  AC: AC3, AC4, AC5
  点検: 片側終了の応答、既に交差したCloseの応答、実所有者の回収。
  検証: 同じ終了要求を発行しない負対照、同じ物理回線で通常HTTPと専用経路を確認。
