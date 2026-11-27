# テスト結果 · LinuxでCodexの会話を新しいworktreeへ分岐する

## T1 · Gitの確認と子の起動

- 対象のRust分岐テスト12件と、現行の報告元・前面を確認する実PTYの管理WebSocketテスト1件が通過した。
- 配布用バイナリで同じ場所とworktreeが同じ確認IDを持つことを確認した。元のCWD、会話UUID、Git HEADの変更で古い確認を拒否し、子やブランチは増えなかった。引用符を含む元のサブディレクトリから分岐すると、新しいworktreeのルートが子のCWDと `--cd` の一引数に入り、起動は1回だった。元の未コミット変更・indexを保ち、実PTYの準備、通常入力、分岐元注記を観測した。
- Codexの同じ場所の実CLI・TUIと、Claude Codeの同じ場所の実CLIが通過した。
- 確定旧配布版 `39fbb1fe` は `wrong_engine` で拒否し、Gitと子に変更は0件だった。同じ旧版では新しい共通確認を求めるスモークが次の検査で失敗した。

```text
    assert worktree["status"] == "available" and worktree["preview_id"] == current["preview_id"]
AssertionError
```

- Claude Codeのworktreeの実Git・PTY試験も通過した。変更後のHEAD・重複ブランチ・並行予約を拒否し、Git作成後の認証失効は確定パスを残して子を回収した。Gitの結果が分からない場合は予定パスを返した。

## T2 · 子の報告と通知の配送

- 通知選択・未選択・開始接続の切断の3件を実GitとPTYで確認した。承認待ち、無報告、元と同じ会話UUIDでは入力0バイトだった。同じ前面の子が別のUUIDを実フックで報告すると、選択時のみ本文とEnterが各1回届いた。通知の確定結果、元・新worktreeのパス、同じPID、子への通常入力を照合した。開始接続の切断後は別の有効接続で見送りを取得し、子が報告しても入力は0バイトだった。
- 最初の候補では新UUIDが子の確認に現れても、通知監視は `detected` に留まった。物理入力の証明を得た後に、内部の読み手が通常管理専用の報告読取りで拒否されていた。内部のfork読み手に限って既存の子runと報告世代を取得し、同じ実PTYの試験が通過した。
- 分岐モジュールのRustテスト13件、既存の通知の実PTYを含む11件、PTYの同一・別プロセス照合と同PIDでの実行ファイル交代の3件が通過した。Claude Codeの既存実PTYで、入力済みの欄、手動入力、本文後の資格・run失効、部分受理と受領不明を観測した。
- 実PTY管理WebSocketの報告元交代試験も通過した。内部読み手から得た現在の子報告で書込みを認可し、同じ前面グループで報告元の物理プロセスが交代した後は書込み処理を実行せず拒否した。

## T3 · CLI、Vue、Linux端末版

- 固定候補の実CLIと外側TTYで、会話の分岐先として作成したGit worktree、その子のrun、承認入力、新UUIDの実フック、本文とEnter各1回、通知結果と通常入力を確認した。TUIは既存のWとCtrl+Nを使用した。同じ場所へのCodex分岐は両入口で通過した。
- 配布Vueの実ChromiumでCodexの同じ場所とworktree通知、Claude Codeの同じ場所・worktree・通知を確認した。Codexのworktreeでは対象の子の表示、開始1回、フック後の本文とEnterの全量受理、パスと通知表示、通常入力を照合した。最初の試験では端末画面の文字だけを待って失敗したため、Codexの試験子に独立画面を用意し、直接収録した入力を待って確認するよう修正した。
- Vueの型検査と関連149件が通過した。VueとRustの配布用ビルドが通過した。

## T4 · 配布検証と負の対照

- Codexの実Git・実PTYで、本文を受け取った同じ子が承認画面を表示するとEnterは届かず `partial` になった。結果を4回照会しても入力は増えず、その後の通常入力が届いた。
- 共通のPTY所有者の試験で、本文まで受理した後に接続を失効した場合と、本文・Enterを受理した場合の両方で、呼出元への書込み確認を保留した。両方とも結果不明を返し、保留を解除しても入力は増えなかった。これは実PTYのバイトと上位の確認欠落を照合する試験である。管理WebSocketと通知台帳の試験では、`partial`・`outcome_unknown` の確定と再送の拒否も確認した。
- 別の物理報告元は、PTYのプロセス比較と、同一前面グループで報告元を交代させる共通の管理WebSocket試験で検証した。
- Claude Codeの端末版の通知とCLIのworktree通知の回帰が通過した。CLIの初回実行では7項目中1件が、通知先確定前の入力の扱いで見送りになった。同じ候補でCLIを単独で実行すると7件通過した。並行実行との因果は未確認。
- 隔離した固定候補 `d3cf42c9` から元UUIDとの一致を拒否する条件だけを除外した。元UUIDの実フック報告時点で入力が届き、同じfixtureの無送信検査が失敗した。確定候補ではこの検査が通過した。

```text
    assert captured.read_bytes() == b""
AssertionError
```

## 失敗の証跡 · 確定候補のスモーク初回

確定候補 `8c2d7073` でCLIのworktree通知が届かず、後続2件は実行されなかった。同じ候補のCLI単独再実行と未実行2件の単独実行は通過した。初回の入口は承認画面が見えただけで入力しており、監視側の子識別を確認できていなかった。

```text
$ python3 /tmp/sodashitsu-codex-smoke-8c2d7073/scripts/smoke_agent_fork_codex.py /workspaces/sodashiitsu-rust/target/release/soda /workspaces/sodashiitsu-rust/target/release/sodactl --cli-worktree-notice
Traceback (most recent call last):
  File "/tmp/sodashitsu-codex-smoke-8c2d7073/scripts/smoke_agent_fork_codex.py", line 710, in <module>
    exercise_worktree_notice_client(Path(directory), str(Path(sys.argv[1]).resolve(strict=True)), cli, flags == ["--tui-worktree-notice"])
  File "/tmp/sodashitsu-codex-smoke-8c2d7073/scripts/smoke_agent_fork_codex.py", line 540, in exercise_worktree_notice_client
    data = captured_notice_bytes(captured, b"\x1b[201~\r")
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/tmp/sodashitsu-codex-smoke-8c2d7073/scripts/smoke_agent_fork.py", line 706, in captured_notice_bytes
    raise AssertionError(("missing PTY input", captured))
AssertionError: ('missing PTY input', b'')
smoke: fail (exit 1, 6 本)
aidev smoke exit: 4
```

CLIスモークの承認入力は、実CLIが照会した操作と子の組を使い、サーバーの `awaiting_input` を別接続で観測してから送るように修正した。固定製品バイナリでCLIを2回連続、TUIを1回実行し、通知本文・Enterと通常入力をそれぞれ確認した。

## 確定候補 `2d8ae7f3` の判定

- 固定コミットの隔離worktreeから確定配布物を使い、aidev smoke 6本がすべて通過した。管理の同じ場所とGit worktree、通知の選択・未選択・切断、本文後の承認画面、CLIとTUIのworktree通知、CLIとTUIの同じ場所をそれぞれ確認した。
- 設計・タスクのAC被覆は `aidev coverage --strict` で9/9件だった。
