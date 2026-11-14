CHECK: findings
FINDINGS: 1
- [should] palette_index の radix 枝は from_str_radix を直接使うため、prefix 後の '+' を受理して `0x+1`/`0o+1`/`0b+1` を index1 と解釈する。JS Number 契約では無効であり、OSC4 に原典にない色応答を返す。root が原典実行で各入力は無応答、decimal `+2` は応答することを確認済み（radix-plus-proof.json）。radix 数字部の文法を別途検査し、正当な decimal 符号や指数を維持して比較すること。— 根拠: crates/terminal/src/query.rs:296–307 [conv:-]
