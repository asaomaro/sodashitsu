# 判断の記録

## D1: 利用操作のまとまりでfull/autonomousを継続する
- 背景: 利用者は全移行の自律継続、粗い利用単位、各task commit/pushとmainへの履歴保持mergeを指示した。
- 決定: 会話の専用対象・開始・送信・停止・GTK・結合検証を一つのfull workで扱う。上流はSol medium、実装と内部独立点検はTerra medium、一次照合と実検証/Git/ゲートはrootが担う。
- 理由 / 代替案: server/UIごとの別workや個別ボタン単位では一連の利用完了を表せない。共有状態・所有に関わるためlightにしない。
- 影響: 既存現在形式だけを対象にし、旧Node互換・初回引継ぎは含めない。別worktree通常配布物のsmokeと独立最終review後に統合する。
