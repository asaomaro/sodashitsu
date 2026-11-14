CHECK: findings
FINDINGS: 1
- [should] EXPLICIT_SPACE の除外が LEADING_WIDE_CHAR_SPACER だけなので、全角文字の内部後続 placeholder（WIDE_CHAR_SPACER）にも「印字された空白」の bit が付く。前の全角 glyph を上書きすると後続セルの WIDE_CHAR_SPACER だけが除去され、EXPLICIT_SPACE が残った空セルを reverse BS が内容ありと判定して1列右へ戻る。8x3で `abcdef漢Z\x1b[1;7HA\x1b[?45h\x1b[2;1H\x08X` がこの経路を通る。両方の内部 placeholder を明示 space と区別し、glyph 上書き後の reverse BS を検証すること。— 根拠: third_party/alacritty_terminal/src/term/mod.rs:1012（分類）、:1026（後続 flag の除去）、:1158（内部後続 space の生成）、:1455（内容判定） [conv:-]
