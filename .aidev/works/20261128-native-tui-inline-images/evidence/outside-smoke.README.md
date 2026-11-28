# コミット済みの外部 worktree 起動

`outside-smoke.tar.gz`: 2,897 bytes、SHA-256 `6ab80fd52cac6d78600ce087d0ee2e5a8866bc28dbc70293ddfc2a11e9e09ecd`。

固定コミット `3548449d` の保持 worktree `/workspaces/sodashiitsu-rust-tui-images-smoke-3548449d` から、新しい通常 smoke 入口を実行した。製品は検証済み固定 v5、SHA `cdaccdd6e99449d64992c4eaf4412f773361bb42094b4b0c6c70b65df178a7f0`。

`SODA_TEST_TUI_IMAGES_ACK_ONLY=1` による実 TTY の画像・ACK 起動ケースに絞り、重複する15実端末ケースや全単体試験を実行していない。aidev smoke exit0。root の一時設定は元バイトに復元して cmp0。復元 SHA は `1c3e96df13acf8fd7d4243cb39611dc0faa9afeb1899ced7693dd3786f2edfb8`。アーカイブにはコマンド・元出力・終了・manifestと、その起動ケースの出力を含める。
