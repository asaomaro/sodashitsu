# Decisions: 20261216-20261217-native-tui-extra-linux (`T9.03.extra-linux`)

## D1. スクロールバックコピーへのローカル OS クリップボードヘルパー統合
- **決定**: `crates/tui/src/clipboard.rs` に `write_text()`（64 KiB 上限、`local_source()` 再利用で SSH 時は抑止、X11 `xclip -selection clipboard -in` / Wayland `wl-copy --type text/plain;charset=utf-8`、`Stdio::null()` でバックグラウンド選択デーモンの FD 継承ハングを防止、2 秒タイムアウト＋確実回収）を追加し、`view/tab.rs` の `Osc52Outcome::Sent` 後のみ実行する。
- **理由**: VTE や OSC 52 無効端末でもコピーを確実に動作させつつ、SSH 越し誤書込みや部分送信／取消時の誤発火を防ぐため。

## D2. `foot` の Sixel 扱いと `selection-target=none` 検証
- **決定**: 実 `foot 1.16.2` プローブで `\x1b[?62;4;22c\x1b[6;17;8t`（XTerm DECRQM 1070/80/8452 非応答）を確認したため、`docs/tui.md` の Sixel 契約どおりテキストフォールバック＋PTY 継続として検証し、`foot.ini` に `selection-target=none` を明示設定して `foot` ネイティブ OSC 52 によるマスクを排除し、`wl-copy` ヘルパー単独での Wayland クリップボード保存を証明する。
