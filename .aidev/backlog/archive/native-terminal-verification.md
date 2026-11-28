---
backlog: native-terminal-verification
kind: topic
---

# native-terminal-verification

<!-- 項目は行頭の `- [x]` で書く（見出しに書くと aidev status の未着手件数から漏れる） -->
- [x] VTE vendor単体試験の既存OSC 6件を現行の有界入力・終端仕様と照合し、期待値または製品の問題を修正する。Kitty追加前7e5c96ccのcore/ansiでも同じ6件が失敗し、今回の追加による退行ではない。（出典: .aidev/works/20261128-native-kitty-cli-images/test-result.md） 完了: 20261128-native-terminal-vendor-tests / a3b3a454・5a2d433a。通常入口でstd/ANSI55・no_std core35・no_std/ANSI57、各failed/ignored/filtered 0。根拠: .aidev/works/20261128-native-terminal-vendor-tests/test-result.md。
- [x] Alacritty vendorのwindow_title単体試験を現行のタイトルstack上限32と照合し、固定4096期待の追従漏れを修正する。Kitty追加前7e5c96ccと定数・push/pop・同試験がbyte一致し、kernel全unitでは149成功/この1件のみ失敗。（出典: .aidev/works/20261128-native-kitty-cli-images/test-result.md） 完了: 20261128-native-terminal-vendor-tests / a3b3a454・5a2d433a。window_titleで32/33件と新しい32件の逆順pop、kernel単体150成功/失敗・skip0。根拠: third_party/alacritty_terminal/src/term/mod.rs::tests::window_title と同work/test-result.md。
