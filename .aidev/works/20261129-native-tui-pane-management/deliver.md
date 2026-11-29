# 着地: 通常TUIの個別ペイン改名・終了

Linuxローカル通常TUIで `Ctrl+B P` による改名・消去、`Ctrl+B x` と単独 `y` による終了を提供する。対象pane/runとactorの計画済みafterを照合し、描画ACK後の最終verifyまで入力を止め、存続する同runまたは元の端末へ戻す。

- T1 `25fc34e1`: private契約、actor更新/証明/受付後の所有。
- T2 `d440b9fa`: 操作・表示・厳密分類・Return・入力境界。F17の既存504とprivate本文上限も修正。
- T3 `43c99b4a`、補強 `8c0e0694`: 実TTY17シナリオ、恒久smoke入口と利用手順、停止改名と名前付き終了の一続きの検証。
- 関連187 unique成功、6実負対照の意図した失敗と実復元・同保存正例成功。独立taskcheck T1/T2・cross・fresh final R1は各0。固定候補と更新コミットの外部worktreeで正式smoke成功。

着地方法は利用者の事前承認に従い、各ローカルコミットを作業ブランチへpushし、strict検査後に履歴を保持してmainへmerge・pushする。PR・squash・rebaseは行わない。

入替え・比率変更・別tab/workspace移動、他OSや遠隔編集は本workの対象外。T9.02.pane-managementの1/36は未受入のまま、固定基準の全体81.00929336003963%・完全45/67を維持し、親台帳と進捗資料の検証リンクを同期した。受付後保存の保留はT1、実TTYの結果不明/入力復帰はT3で層別に観測した（D17）。新規利用向けで互換・移行コードは追加していない。

証跡は [test-result.md](test-result.md)、[review.md](review.md)、[最終確認](evidence/final-verification.json)。
