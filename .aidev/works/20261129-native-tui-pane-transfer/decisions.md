# 決定記録

## D1: 別タブ／workspaceへの移動を次の利用経路として進める

- 背景: 全移行をaidevで自律継続し、利用者の利用単位で進める指示がある。同一タブ配置のworkはstrict・独立最終点検・正式起動を通し、main `196e5a6e` へ履歴を保持して統合・pushした。別tab／workspaceへの移動は親台帳と先行workで未完了として保持している。
- 決定: Linuxローカル通常TUIで、既存端末を既存タブまたは新しいタブへ移して同じ実行を続ける一連操作をfull/autonomousの一workにする。source/targetの片側ごとやサーバー／UIごとの子workには分割しない。操作先のworktree保護、空になる元tab/workspace、保存と入力再開まで含める。
- 理由 / 代替案: 元TypeScript版の実在する二操作と保護・後始末をrootが一次読解して移植元にする。前workの同タブ操作と重複実装せず、既存の木編集・観測・入力復帰を再利用する。旧保存形式の互換・移行コードや元画面の完全再現は作らない。
- 影響: 上流はSol medium、実装・内部点検はTerra medium。rootが一次資料、実行検証、aidev状態、コミット・pushを担当する。ユーザー判断を要する新事項は現在ない。旧版ソースは固定参照を読み取り専用で照合し、実サービス・実stateへは触れない。

## D2: 移植元の移動と保護を起点にし、未確定結果の証明を保つ

- 背景: rootは固定TypeScript版の二つのmove、空のtabの後始末、同worktree判定と試験を直読した。端末実行の稼働チェックは移動モデルに無く、表示専用アンカーはrequireTerminalPaneで拒否される。
- 決定: 稼働・停止の両方の既存端末を扱い、元のUUID・稼働状態を保つ。所属変更に伴う通知・権限・関連表示と、source/target両側の全runを調べる。結果不明で操作前の状態が見えただけの復帰は許さず、確実な未適用か予定afterの証明を求める。
- 理由 / 代替案: 同じタブの受入済み入力安全性を新しい所属でも維持する。古いサーバー／保存形式向けのlenient例外と逐語イベント互換は引き継がない。Slotにworkspace UUID fieldがあるとの初期推測は実物で否定し、実際のNoticeStateが持つWorkspaceChanges等をresearch対象にする。
- 影響: requirements AC4/AC6/AC7とresearchの確認事項に反映。具体的なworktree識別・所属の更新・候補画面の証明方式は既存Rustコードを一次照合して設計する。
