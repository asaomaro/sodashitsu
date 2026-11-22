# テスト結果 · LinuxのWayland画像クリップボード

## 受け入れ基準ごとの検証

- AC1。専用のheadless Sway上の実 `wl-copy` に4形式の画像を登録した。外側実TTYのCtrl+Vから、HTTPで保存したファイルのバイト、同じ内側PTYへのパスと通常入力の前後、ペインのブラケットペーストあり・なしを確認した。
- AC2。テキストの選択と利用できないWaylandソケットで同じペインへCtrl+Vを送った。X11のDISPLAYも設定し、Waylandで正常・利用不可の双方においてxclipの起動を監視した。別の隔離XvfbでX11の通常動作も確認した。
- AC3。画像HTTP201の応答を保留したままペイン巡回、PTY再起動、管理ログアウトを行い、別runに旧パスや保留キーが渡らないことを確認した。実TTYを描画停止中にしたまま、期限で補助プロセスのPIDが消えることも観測した。
- AC-I1。貼る対象のペインを外側の実画面で確認し、拒否表示、切替、取得中の終了、シェルの画面と属性への復元を観測した。

## 失敗の証跡

X11までの配布バイナリへ新しいWayland試験を掛けると、通常のCtrl+Vのバイトが届き、画像のパスを期待する検査で失敗した。

```text
$ SODA_TEST_SWAY=/tmp/soda-wayland.Nrznk5jE/root/usr/bin/sway SODA_TEST_SWAY_LIBRARIES=/tmp/soda-wayland.Nrznk5jE/root/usr/lib/x86_64-linux-gnu SODA_TEST_WL_CLIPBOARD_PATH=/tmp/soda-wayland.Nrznk5jE/root/usr/bin:/usr/bin:/bin PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_clipboard.py /tmp/soda-native-tui-wayland-baseline/soda --wayland
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py", line 346, in <module>
    main(soda, "Wayland")
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py", line 209, in main
    assert path.parent == state / "clipboard-images" and path.suffix == f".{suffix}"
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
```

## 起動確認

外部worktreeの `42ecbc61` でTUI単体47件、実サーバーの端末配信14件、配布バイナリの実PTY5本に成功した。製品コードの同じ固定候補 `87048a96` では試験の観測を強化し、配布版のWayland・X11とフォーマット、差分チェックを再度通した。完全なログは `/tmp/soda-native-tui-wayland-fixed-42ecbc61.log` と `/tmp/soda-native-tui-wayland-fixed-87048a96.log`。

```text
smoke: 20261122-native-tui-clipboard-wayland
$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && ./scripts/smoke --tui-clipboard-wayland
ok Linux Wayland clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && ./scripts/smoke --tui-clipboard-x11
ok Linux X11 clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 3 本)
```

## 未検証の範囲

実機試験はLinuxのSwayとXvfbで実施した。別のWaylandコンポジターの許可やフォーカス条件、他OS・WSLのWindows側の画像取得、SSH元のクリップボード、ファイルと画像描画、質問、通知は親T9.03で扱う。Waylandの起動確認は既存の `soda tui --input` を使う環境依存の試験として `scripts/smoke --tui-clipboard-wayland` で実行した。
