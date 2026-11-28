# レビューガイド · 実Chafa画像を同じ端末で読む

## 変更概要

Linuxのローカル/SSH Webと固定run専用窓で、Chafa 1.14.0の直接RGBA・明示c/r・分割APCを既存PNGセルへ変換して表示する。新しいwireや画像承認は追加しない。[仕様](design.md) [検証](test-result.md)

## 重要な境界

- `third_party/vte/src/lib.rs:210` は先頭G、STの分割と取消だけを既存lexerで扱う。VTEに時計や画像bufferを持ち込まずno_stdを維持する。
- `third_party/alacritty_terminal/src/term/kitty_graphics.rs:9` はKitty本文だけ未使用pad bitを許す。標準alphabet・正確padding・サイズは維持し、受信rawを原画像の意図へ修復しない（D5）。
- 同ファイルの `encode:227` は有界stream writerで完成PNGだけを返す。未完はセル/ID/カーソルを変えず、10秒/形式/上限違反で保留を解放する。
- `third_party/alacritty_terminal/src/term/mod.rs:1112` で既存PNG配置を共用し、Kittyだけ列を進める。iTerm2と8資産を共有する。
- `crates/terminal/src/live.rs:73` と `crates/server/src/runtime/panes/owner.rs:2053` はEOF/poison時の回収と無出力の期限wakeを所有する。既存next_deadlineの同期/ready意味は変えない（D2/D4）。
- `web/src/components/AgentTerminalWindow.vue:47` は既存の固定workspace/pane/run検査のまま画像をopt-inする。投影とrendererの現在性/Blob解放を再利用する。

## 検証の読み方

1004 unique成功と外部594bb450の起動確認、fresh final指摘0。Web733や絞込みの再実行を二重計上しない。実PTY/OpenSSH/Chromium/GDKの画素と同run入力を確認した。外部のbbox nullは新testのpoll修正だけで解消し、候補binaryは同じ。

既存vendorのOSC6失敗は変更前と同値、タイトルstack1失敗は定数/方法/試験が変更前とbyte一致。別backlogへ記録しglobalallgreenとは主張しない。source/asset/binaryのSHA、失敗/成功の生ログと取得できなかったmetadataの開示はevidenceとtest-resultにある。

## 支持範囲

他OS/Wayland、独立TUIの画像出力、Sixel、Kittyの保存ID/圧縮/外部媒体/自動配置は対象外。Chafaはテスト用に隔離し製品依存にしない。全Rust移行の残件は親台帳で追跡する。
