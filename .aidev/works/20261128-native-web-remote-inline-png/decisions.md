# 決定記録

## D1: 次の利用単位はSSH先の既存セル指定PNG表示とする

- 背景: ユーザーの全移行を止めず進める指示と、親T13.01の未完範囲、ローカルPNGの既存受入、直前Git workのdeliverに基づく。rootが現物のWeb側とB側の画像購読拒否を直接確認した。
- 決定: 既存形式・既存OpenSSH・Linux Webに絞り、画像を読む→履歴→同じ端末への入力という約4taskの一つのworkにする。状態・輸送・描画の所有を跨ぐためfull/autonomousを選ぶ。別画像基盤・移行互換・新SSHを作らない。
- 理由: ローカルのセルモデルとparser、既存muxとVue画像layerを接続すれば受入が閉じる。Kitty全体・遠隔TUI・他OSは別の利用単位として残す。
- 影響: state/metrics/承認/check更新・commitはroot、上流整理はSol medium、実装・検証・内部独立点検はTerra medium。rootは一次資料を直読する。利用者確認を追加せず既存授权内で進める。
