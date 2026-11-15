# native terminal engine review

## タスク点検ログ
- T1 R1 must: CSI 1 Jがcursor line=1の前行を消さない境界を修正（>1→>0）。手製native回帰試験を追加し、fix-only負対照とexact復元/再build正対照を残す。根拠 third_party/alacritty_terminal/src/term/mod.rs clear_screen / tests/native_engine.rs erase_above [conv:regression-negative-control]

- T1 R2: CHECK: ok / FINDINGS: 0。修正差分とproduction smoke拡張を独立再点検。

- cross R1 should: OSC BEL終端を除外する説明を修正。OSCはBEL/完全ST、DCSは完全STとdocs/owned noticeを揃え、実装/native試験/smokeと一致させた。[conv:-]

- cross R2: CHECK: ok / FINDINGS: 0。BEL/ST説明修正差分と親進捗を確認。

## ラウンド1（fresh final）
- [must] C0 LF/VT/FFがLNMを反映する通常newlineに接続されていない。mode20設定/解除とESC Dの区別を手製回帰試験にし、通常newlineへ直接結線する。根拠 third_party/vte/src/ansi.rs execute [conv:regression-negative-control]

独立context native_engine_final。指摘1件のためcodingへ差戻し。

## ラウンド2（fresh final修正再review）
独立native_engine_final: CHECK: ok / FINDINGS: 0。R1 LNM接続とnative正負/production smoke/現在docsの修正差分を確認、未解決指摘なし。rootはAC1–3のnative直接経路/通常機能/有限所有と証跡を照合、coverage3/3 gap0。
