CHECK: findings
FINDINGS: 1
- [should] mirror_osc はセミコロンがない raw body を一律 native fallback に渡すため、有効な識別子だけの OSC2/OSC7 が wrapper に届かない。既存 title/cwd の後に空 body を送る操作で metadata が古いまま残る。root が原典実行で OSC2 は title を空へ、OSC7 は cwd を null へ変更することを確認済み（osc-empty-proof.json）。識別子の終端を raw.len() としても扱い、空 body の対象 OSC を同じ借用イベント経路へ送ること。— 根拠: third_party/alacritty_terminal/src/term/query.rs:156、:164–165 [conv:-]
