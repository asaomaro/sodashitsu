CHECK: findings
FINDINGS: 4
- [should] コピー抽出の共有APIは `Result<String, CopyError>` を返す一方、同じ行の説明とコピーの図ではBrowseが選択証拠もViewerへ返す。T2の `CopyIntent` が保持する証拠を、T1のどの型または戻り値から取得するかを一致させる。 — 根拠: architecture.md:49–51,84,132–135 [conv:-]
- [should] `OuterMouse` の型定義には先頭byte時の適格性を表す欄がない一方、同じ行は解析時にその適格性を付与するとしている。無効報告をDecoderで消費して適格な報告だけを渡すのか、epochまたは別の値に適格性を載せてViewerへ渡すのか、境界を明記する。 — 根拠: architecture.md:73,76,78 [conv:-]
- [should] 閲覧と復帰のシーケンス図はDecoder／Interactiveへのepoch公開を無条件に示している。本文はマウス能力にかかわらず描画世代を発行し、Decoderへのマウス用epoch公開はマウス能力が使える場合に限っている。図でも描画証拠の確定とマウス用epochの公開条件を区別する。 — 根拠: architecture.md:71,76,111,118,122 [conv:-]
- [should] OSC 52の進捗計測を実writeの成功件数としている一方、送信結果の判定には累積バイト数を使うとしている。成功した各writeの返却バイト数をTerminal側へ加算する契約に揃える。 — 根拠: architecture.md:86 [conv:-]
