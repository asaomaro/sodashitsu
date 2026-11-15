# native terminal engine review

## タスク点検ログ
- T1 R1 must: CSI 1 Jがcursor line=1の前行を消さない境界を修正（>1→>0）。手製native回帰試験を追加し、fix-only負対照とexact復元/再build正対照を残す。根拠 third_party/alacritty_terminal/src/term/mod.rs clear_screen / tests/native_engine.rs erase_above [conv:regression-negative-control]

- T1 R2: CHECK: ok / FINDINGS: 0。修正差分とproduction smoke拡張を独立再点検。

- cross R1 should: OSC BEL終端を除外する説明を修正。OSCはBEL/完全ST、DCSは完全STとdocs/owned noticeを揃え、実装/native試験/smokeと一致させた。[conv:-]

- cross R2: CHECK: ok / FINDINGS: 0。BEL/ST説明修正差分と親進捗を確認。
