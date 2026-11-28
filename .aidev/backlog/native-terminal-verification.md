---
backlog: native-terminal-verification
kind: topic
---

# native-terminal-verification

<!-- 項目は行頭の `- [ ]` で書く（見出しに書くと aidev status の未着手件数から漏れる） -->
- [ ] VTE vendor単体試験の既存OSC 6件を現行の有界入力・終端仕様と照合し、期待値または製品の問題を修正する。Kitty追加前7e5c96ccのcore/ansiでも同じ6件が失敗し、今回の追加による退行ではない。（出典: .aidev/works/20261128-native-kitty-cli-images/test-result.md）
- [ ] Alacritty vendorのwindow_title単体試験を現行のタイトルstack上限32と照合し、固定4096期待の追従漏れを修正する。Kitty追加前7e5c96ccと定数・push/pop・同試験がbyte一致し、kernel全unitでは149成功/この1件のみ失敗。（出典: .aidev/works/20261128-native-kitty-cli-images/test-result.md）
