CHECK: findings
FINDINGS: 3
- [should] AC1の「キーとマウスで過去/最新へ移動」とAC2の「範囲選択」だけでは、機能要件にあるページ移動、履歴の両端への移動、行選択、scrollbarの各経路が欠けても合格できる。各操作を受け入れ基準に明記する。 — 根拠: requirements.md:41、requirements.md:43、requirements.md:57、requirements.md:58 [conv:-]
- [should] キーで入るcopyモードと、ホイールなどで始める履歴閲覧の所有規則を区別できない。たとえばマウスで履歴を読んでいる最中に現在のrunがマウス報告を要求した場合、履歴の座標での操作を閲覧側が受けるのか、最新表示に戻ってからアプリに渡すのかを機能要件と相互作用の基準で定める。 — 根拠: requirements.md:28、requirements.md:43、requirements.md:60、requirements.md:70 [conv:-]
- [should] 機能要件は描画/ACK確認後の通常入力再開を求めるが、AC5とAC-I4・I5は復帰後に入力できることと切替境界での漏れだけを確認する。描画/ACK確認前に次の通常入力が実PTYへ届かないことを受け入れ基準に含める。 — 根拠: requirements.md:45、requirements.md:61、requirements.md:69、requirements.md:70 [conv:-]
