# 検証 · 入力待ち・完了の通知を受け、あとから対象ペインに戻る

## T1 · Codex報告の物理的な所有

- 実PTYに独立した前面ジョブを起こし、Codex名の隔離fixtureから実pane.sockへStart、Submitted、Stoppedを送った。認証済みの受理、候補なしからSubmittedとStoppedの別々の状態、証明を欠く同一turnのContinuedによる取消、次のturnでの通常の実PTY入力による候補の解消を確認した。証明なしでも既存報告は受理し、古いturnと別runは拒否した。現在の予約入力の回帰も含め3件が通過した。 `/tmp/native-local-t1-scheduled.log`
- 証明の物理ワーカーを意図的に止め、200msで呼出側が証明なしで戻り、専用枠は実ワーカーが戻るまで保持されることを確認した。別の実ソケット試験で証明なし報告を受理した。証明の停止と報告の受理を同じソケットに組み合わせた試験は未実施。 `/tmp/native-local-t1-proof-budget.log`
- 候補のプロセス証明が異なる場合は確定せず、同一turnの継続だけが候補を消す単体試験が通過した。 `/tmp/native-local-t1-candidate.log`
- 実PTYの最初のfixtureはCodex相当のプロセスがPTYのルートと同じgroupとなり、認証済みの報告だけが受理され候補は作られなかった。通常のジョブ制御下で別の前面groupに置き、製品のガードを変えずに通過した。作業終了時は試験用接続を解放してから再現試験のサーバーを閉じる。
- 対象クレートの書式検査と差分検査が通過した。全依存を含む書式検査は作業範囲外のvendored例・テストの欠落と書式差で止まる。T1単独で物理証明を外した製品対照は実行していない。固定配布候補の負の対照はT6で行う。

## T2 · 実CodexのStop受理と入力欄の計測

実Codex 0.172.0を、外部経路のないloopback・PID名前空間、専用設定、認証情報なしの固定モデルfixtureで実行した。サーバーの `Reports::apply` が同じrunと公式turnのStopを受理した時点から、現在の実PTYの同じ画面で `ScreenIdle` と空の編集可能な入力欄を初めて同時に観測した時点までを、単調時計で記録した。前面のPID・開始・process groupを前後で照合した。

旧判定の固定隔離版では、約6秒間の20回で一度も条件を満たさなかった。Codexの画面に `← for agents · ? for shortcuts` と右側の警告が出ており、既存のフッター判定が先頭から一致しなかった。隔離コピーの判定にこの接頭辞だけを追加すると5/5件で条件を観測した。最初の真の観測は7.842〜333.339ms。試験のサンプリング粒度は約300msで、各値は確認時刻の上限を表す。製品にはこの計測用の反復観測を追加しない。

```text
{"trial": 1, "stop_report": "ReportAccepted", "same_run": true, "same_foreground_process": true, "same_official_turn": true, "ready": "ScreenIdle and editable_composer on one visible snapshot", "lower_ms": 0, "upper_ms": 333.339, "observer_successes": 2, "observer_429": 0, "sampling_seconds": 0.3}
{"trial": 2, "stop_report": "ReportAccepted", "same_run": true, "same_foreground_process": true, "same_official_turn": true, "ready": "ScreenIdle and editable_composer on one visible snapshot", "lower_ms": 0, "upper_ms": 313.539, "observer_successes": 2, "observer_429": 0, "sampling_seconds": 0.3}
{"trial": 3, "stop_report": "ReportAccepted", "same_run": true, "same_foreground_process": true, "same_official_turn": true, "ready": "ScreenIdle and editable_composer on one visible snapshot", "lower_ms": 0, "upper_ms": 7.842, "observer_successes": 1, "observer_429": 0, "sampling_seconds": 0.3}
{"trial": 4, "stop_report": "ReportAccepted", "same_run": true, "same_foreground_process": true, "same_official_turn": true, "ready": "ScreenIdle and editable_composer on one visible snapshot", "lower_ms": 0, "upper_ms": 11.963, "observer_successes": 1, "observer_429": 0, "sampling_seconds": 0.3}
{"trial": 5, "stop_report": "ReportAccepted", "same_run": true, "same_foreground_process": true, "same_official_turn": true, "ready": "ScreenIdle and editable_composer on one visible snapshot", "lower_ms": 0, "upper_ms": 28.76, "observer_successes": 1, "observer_429": 0, "sampling_seconds": 0.3}
```

途中試行は、前試行の追加モデル要求が共有キューに残ったことと、公式フックの別出力がまだ書き終わっていなかったことで中断した。試験側でpaneごとに印を照合し、出力完了を期限付きで待つよう変更して、5件の一連の試行を実行した。生ログ `/tmp/soda-stop-measure-prefix-run3.log`。最終試行後に隔離したCodexプロセスの残留はなかった。

### 実Codexの報告元

固定T1 `e2f42e47` の隔離コピーで、実Codex 0.172.0の通常起動2件と `--no-daemon` 2件を別々に調べた。Start、Submitted、Stoppedは既存の報告経路で受理されたが、4件とも候補は0だった。内部記録ではTTYを持たないフックのpeerは `reporter_ancestry` で失敗し、分類・pin・前面照合へ進まなかった。通常起動ではフックと前面Codexの間に別のTTYなしCodexデーモンがあり、`--no-daemon` の場合は直接または同じフックのシェルを介して前面Codexが親にいた。

受理されたStopと画面の空欄だけでは、物理報告元を確認したことにはならない。既存の物理照合を弱めず、必要な範囲で別の完了専用照合を検討する。 [OpenAIの共有デーモン実装](https://github.com/openai/codex/blob/main/codex-rs/app-server-daemon/README.md) 生ログ `/tmp/soda-stop-t1-{ancestry,nodaemon,stage}.log`。

隔離したT1コピーに完了専用の親子照合を試作した。実Codex 0.172.0の `--no-daemon` で2/2件がSubmitted候補からStopped候補を作成し、旧報告元の照合は候補なしのままだった。既定の共有デーモンでは2/2件とも完了候補なしだった。通常のPTY、実配布相当の `sodactl`、同じ前面runを使い、別ネットワークとPID名前空間内だけで計測した。試作生ログ `/tmp/soda-stop-t1-prototype-{nodaemon,daemon}.log`。この試作の結果は、配布版での最終通知の成立を示すものではない。

### T2の製品経路

Rustの実PTY対象4件と新しいフッターの判定1件が通過した。Stopを受理して450ms後の画面取得は1回。Continuedが取得前または物理ワーカー保留中に届く場合は未採用で、取得後も再試行は増えなかった。同じPIDで別の実行ファイルにexecした場合は、有界な実行像だけの最終検査で拒否した。その検査の保留中に実runをStop/Startした場合は新しいrunを確認し、旧結果は採用されなかった。検査後の応答を既存の鮮度上限より長く保留した場合も採用せず、画面は追加取得しなかった。T2は候補を確定するところまでなので、通常利用者への通知はT3以降で検証する。

実画面の接頭辞、暗いプレースホルダー、カーソルと警告の条件、不完全なフッターの拒否を同時に確認した。対象クレートの書式検査・差分検査も通過した。生ログ `/tmp/native-local-t2-r2-{scheduled,detector}.log`。固定候補での実CLI統合と製品条件を外した負の対照はT6に残る。

### 組み込みCodexの実フックからT2の候補確定

Codexの従来の報告元を取得できない場合だけ、完了専用の有界な照合を追加した。既存の別の実行ファイルや想定外の中間プロセス、通常の共有Codexデーモンは各2件とも候補を作らなかった。引数は単体試験で完全一致、欠落、別エンジンと余分な引数を検証した。異なる引数を使った実CLI試行はモデル要求前に中断し、実機の負の対照としては数えていない。生ログ `/tmp/soda-stop-t1-refine-*.log`。

作業元に統合した差分で、新規PTY単体試験1件、候補の単体試験1件、実PTYの対象4件と対象クレートの書式・検査が通過した。隔離した同じ製品ソースに非公開の判定ログだけを加え、Codex 0.172.0の `--no-daemon` を実行した。前面が同じ各runのStopからT2の採用がそれぞれ1回成立した。既定デーモンの起動設定は変更していない。生ログ `/tmp/soda-followup-detached-{main-scoped,scheduled}.log`、`/tmp/soda-completion-real.log`。

## T3 · 完了の公開・失効・共有判断

- 実PTYで完了通知を公開し、同じrunへの通常入力で同一UUIDが失効することを確認した。共有判断の保存を保留中に通常入力を受理した場合は、遅れて応答しても保存行は0件だった。物理像の検査の鮮度上限を超えた操作は拒否した。
- 別の実WebSocket試験で、完了の物理像を一時的に確認できない間も接続を維持し、完了と実PTYの入力待ちを同じ一覧で受信できた。確認できない完了への操作は拒否した。既存の入力待ち通知WebSocket試験10件、アタッチ接続の判断投影試験1件、通知プロトコル15件、ワークスペースの書式検査と差分検査が通過した。実SSHを含む投影と固定版の負の対照はT6で行う。
- 凍結した製品差分の隔離ビルドを、実Codex 0.172.0の `--no-daemon`、公式フック、loopbackモデルで実行した。通常の通知購読に同じworkspace・pane・runの完了が1件届き、通常入力の実画面表示と通知の消去を確認した。前面PIDと開始時刻は変わらなかった。生ログ `/tmp/soda-t3-real-e2e.log`、ビルド `/tmp/soda-t3-real-e2e-build.log`。固定配布版の試験にはまだ計上していない。

## T5 · TUIとGTKの通知から正しい実行へ移る

- サーバーは物理像の検査をHubの外で行い、確定時には同じ通知・runと認証済み接続を検査する。保存を止めて実行と通知の終了、接続切断とログアウトを起こす対象試験2件は成功し、確定ファイルが更新されなかった。実PTYの完了確認中にContinuedを受理でき、同じwatchの変更で対象の完了が消え、別ペインの入力待ちは残った。古い結果の公開と旧UUIDの直接再確認は拒否された。実WebSocket試験1件。
- 入力待ちの新規通知に発生時刻を割り当て、重複する報告で同じUUID・時刻となることと、現在のネイティブ保存の時刻なしレコードを読み直せることを関連試験で確認した。同期済みの現行プロトコルからGTKが時刻付き入力待ちと完了を受理する解析試験も通過した。
- TUI単体117件と書式・差分検査が通過した。実TTYの通常起動では二画面の先送り・対応済み、入力制御を確認した。後半は旧ビルドの補助TUIを使って失敗したため、高度な再接続を固定候補で再実行する。
- 隔離したXvfb上のGTKとWebKitで、入力待ち・先送りから対象の専用窓を開き、通常入力、解消、run交代、接続交代、ウィンドウ閉鎖、ログアウトと起動エラーを検証した。最初の応答解析では時刻付き通知のクリックが専用窓の起動待ちで止まった。解析を更新した版は成功した。完了通知からの実画面操作はT6で確認する。

### 端末版の通知移動完了を表示する順序

最初の固定範囲では、実TTYで最初の通知移動後に入力見出しを受けてすぐ一覧を開き直すと、移動確定前に処理されず、既存スモークの後半が止まった。

```text
ok live labels and a background update kept the same list, and physical restoration fenced old input
  File "scripts/smoke_terminal_waiting_list.py", line 119, in main
    end = row_drawn(terminal, b"WAIT_RENAMED", end)
AssertionError: outer PTY did not display b'Waiting for input (1)'
```

通知の仮移動は復帰中の見出しを使い、ローカル側の通常入力とカーソルは最終確認後に有効にした。修正後の実TTYスモークは全4段階、TUI単体117件、書式と差分の検査が通過した。独立再点検の指摘は0件。

## T4 · 配布Vueでの通知の見返しと対象runへの復帰

- 配布Vueの通常ブラウザー試験は実Chromium 11件が成功した。GTK連携用の1件はこの実行の対象外で、隔離Xvfbで別に実行する。実OpenSSHを使い、古い接続の通知とクリックを拒否した。同じ物理接続で解除中の対象を開く場合も、新しく同じrunの購読を確立してから最後の確認へ進んだ。
- 画面内で閉じた通知を共有で先送りし、再読み込みしたブラウザーの同じ機器・ワークスペースの履歴に保持した。同期済みになるまでトーストを追加せず、通知画面を閉じた後のフォーカスも確認した。既存テストの通知枠とブラウザー許可、通知の抑止も通過した。
- 別タブの対象runを準備して確認応答を保留した。ブラウザーが同じrunの通知UUIDの交代を受信してから旧成功応答を渡しても、対象への移動、通常入力、共有判断、共有ズームの変更は0だった。正常時は同じrunへ移動し、フォーカスを得て実PTYに入力でき、共有判断は1回だけ送られた。
- 修正前の正常系では、画面内通知を片付けた時点のフォーカス復元により、移動先の入力欄が編集可能に変わっても選択されなかった。修正後、通知からの移動に限り余分なフォーカス復元を抑え、描画と入力権限の確定を待ってから入力欄を選ぶ。

```text
Error: expect(locator).toBeFocused() failed
Expected: focused
Received: inactive
```

型検査、配布Vueのビルド、書式・差分検査が通過した。履歴の期限・上限、暫定購読中の入力拒否、描画中に続きが届いたときの更新は対象単体でも検証した。

最終差分のWeb単体テストは48ファイル、676件が通過した。

## T6 · 配布版の結合試験と負の対照

実行入口を `scripts/smoke --notification-codex-{ssh,tty,gtk,web}` に登録した。Codex 0.172.0とloopbackの試験モデルを使い、ユーザー、ネットワーク、PID、マウントを隔離する。4種類とも同じ実エンジンの起動と公式フックを使う。固定候補の通過と件数は下に記録する。

### 負の対照

通知サーバーと保存ガードの確定差分 `ff45d63d` を別worktreeで組み立てた。3ファイルで独立した条件だけを外し、対応する試験を別々に実行した。すべて試験失敗による終了101だった。その後の端末版の見出し修正はこの3ファイルを変えていない。

物理報告元の一致を外した対照は、別の証明で停止を受理した候補を検出した。

```text
test runtime::panes::notifications::completion_candidate_tests::accepted_turn_requires_matching_proof_and_continuation_cancels_without_proof ... FAILED
assertion failed: candidate.is_none()
```

公開済みUUIDでContinuedの取消だけを飛ばした対照は、同じrunの通知がすでに使えなくなっているべき場面で操作結果を公開した。

```text
test runtime::panes::hub::prompt_input::scheduled::tests::completion_live_survives_unavailable_image_check_with_waiting_peer ... FAILED
assertion failed: pending_action.await.unwrap().and_then(|candidate|
            candidate.publish(|| ())).is_err()
```

原子的なフォーカス保存時のrun照合を外した対照は、古いrunで保存が確定した。

```text
test runtime::storage::tests::waiting_focus_does_not_commit_after_the_run_or_notice_has_ended ... FAILED
assertion `left == right` failed
  left: Ok(())
 right: Err(Conflict)
```

### 固定候補 `4ae2e140` の受け入れ

固定コミットと実行物の対象ソースを照合し、別worktreeから9本の `aidev smoke` が通過した。同じ版のRust配布物と埋め込みVueを使った。通常のChromiumスイートは11件が成功し、GUI依存の1件は先行する隔離GTKとChromiumの結合起動で別に成功した。既存スモークの設定は実行後に元の内容へ戻した。実Codexに依存する4つの専用入口は、通常のプロジェクト既定スモークでも外部CLIの準備を必須にしないため、個別の指定で起動する。

- AC1 合格（Linuxローカル、Codex 0.172.0の `--no-daemon`）。実Codexの同じ会話・turnで通知1件を配信した。既定の共有デーモンでは同じ前面の証明を確立できず、完了通知を出さない。共有デーモン用の完了確認は親T8.17に残す。実PTYで画面が確認できない場合と、受理結果が来る前後での取消・run交代・枠と鮮度の制御を検証した。
- AC2 合格。配布Vueの実Chromiumとブラウザー許可を使い、隠れた対象、再接続同期、画面内・OS通知、先送りと履歴を検証した。OSの配信デーモンはこの検証の範囲外。
- AC3 合格。実SSHへ入力待ちだけを投影し、完了の直接操作と変更イベントを遮断した。通常接続の共有判断、複数画面、同一UUID、再起動後の復元と入力後の解消を検証した。ブラウザー履歴の期限と件数は関連単体で確認した。
- AC4 合格。実Codexで同じrunのContinuedを受理してから保留したWebの成功応答を公開した。元の選択と物理フォーカスが続き、PTY入力と共有判断の要求は0件。正常時は実TTY・GTKで同じrunを開き、通常入力した。GTKの引渡し前後での旧応答・run交代の検証には既存の入力待ちを使った。
- AC-I1〜AC-I4 合格。実Chromium、外側TTY、GTKの一覧から履歴や対象を操作し、閉鎖と移動後の実入力、失効時の抑止を確認した。

起動確認の生出力。

```text
Detached SHA: 4ae2e140aaee68587eb1d67e2ff5e63399690eae path: /tmp/soda-notification-followup-fixed-lpogj3bw/checkout
3edda3f033a2b2620b24671dd5bf3f1e29d61e6991ee7d9aad4251e61e498cd8  /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda
6b039db531292bbb7df9280e2cafab9bf13525f3c507bf177d99da27da313dcd  /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/sodactl
92c3edae519005a364b210eb062400acde52be1b76b3219e23172756915015f8  /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda-desktop-assistant
7b61633fdac55ea2db5b4c6b2695bcab28ea946376d0a9def812fbf60cdb0d94  /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda-desktop-webview
d47e94111852b65bc172b45a8caf58054af8925e3ecef52d999ac11c346a9fd8  /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/examples/workspace_tab_smoke
bf34c10cead6a66198edd06a48bbb6f1f90ff75396d0fe7c69fb3faa3554b54d  /tmp/soda-notification-followup-fixed-lpogj3bw/checkout/web/dist/assets/app.js
smoke: 20261127-native-local-notification-followup
$ env PYTHONDONTWRITEBYTECODE=1 python3 /tmp/soda-notification-followup-fixed-lpogj3bw/checkout/scripts/smoke_ssh_notification_projection.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/sodactl /home/asaomaro/.codex/packages/standalone/releases/0.172.0-x86_64-unknown-linux-musl/bin/codex
Codex 0.172.0: completed exactly once for the same workspace, pane, and run
attached projection live/current/subscribe/state and direct rejection OK
$ env PYTHONDONTWRITEBYTECODE=1 python3 /tmp/soda-notification-followup-fixed-lpogj3bw/checkout/scripts/smoke_ssh_notification_projection.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/sodactl /home/asaomaro/.codex/packages/standalone/releases/0.172.0-x86_64-unknown-linux-musl/bin/codex --tty
Codex 0.172.0: completed exactly once for the same workspace, pane, and run
TUI: opened the completed notification and typed into its original Codex run
$ env PYTHONDONTWRITEBYTECODE=1 python3 /tmp/soda-notification-followup-fixed-lpogj3bw/checkout/scripts/smoke_ssh_notification_projection.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/sodactl /home/asaomaro/.codex/packages/standalone/releases/0.172.0-x86_64-unknown-linux-musl/bin/codex --web
Codex 0.172.0: completed exactly once for the same workspace, pane, and run
ok real Codex Completed retired before stale confirmation; no selection, focus, input or decision
$ env PYTHONDONTWRITEBYTECODE=1 python3 /tmp/soda-notification-followup-fixed-lpogj3bw/checkout/scripts/smoke_ssh_notification_projection.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/sodactl /home/asaomaro/.codex/packages/standalone/releases/0.172.0-x86_64-unknown-linux-musl/bin/codex --gtk /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda-desktop-assistant /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda-desktop-webview
dbus-daemon[3]: Cannot setup inotify for '/root/.local/share/dbus-1/services'; error 'Permission denied'
dbus-run-session: ignoring unknown child process 77
dbus-run-session: ignoring unknown child process 76
dbus-run-session: ignoring unknown child process 140
dbus-run-session: ignoring unknown child process 139
dbus-run-session: ignoring unknown child process 206
Codex 0.172.0: completed exactly once for the same workspace, pane, and run
dbus-daemon[3]: [session uid=0 pid=3] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=4 comm="/usr/bin/python3 /tmp/soda-notification-followup-f" label="kernel")
dbus-daemon[3]: [session uid=0 pid=3] Successfully activated service 'org.a11y.Bus'
dbus-daemon[288]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=4 comm="/usr/bin/python3 /tmp/soda-notification-followup-f" label="kernel")
dbus-daemon[288]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[3]: [session uid=0 pid=3] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=290 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[3]: [session uid=0 pid=3] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 308
ok Completed exact UUID opened in GTK WebView and typed into original Codex run
dbus-run-session: ignoring unknown child process 257
dbus-run-session: ignoring unknown child process 17
dbus-run-session: ignoring unknown child process 310
dbus-run-session: ignoring unknown child process 317
dbus-run-session: ignoring unknown child process 426
$ env PYTHONDONTWRITEBYTECODE=1 python3 /tmp/soda-notification-followup-fixed-lpogj3bw/checkout/scripts/smoke_terminal_waiting_list.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/sodactl
ok live labels and a background update kept the same list, and physical restoration fenced old input
ok Enter selected the same real waiting run across tabs and again within the selected tab
ok a retired wait could not activate an old row and retained the same displayed run
ok an explicit tab kept its scope and ordinary input
$ env PYTHONDONTWRITEBYTECODE=1 python3 /tmp/soda-notification-followup-fixed-lpogj3bw/checkout/scripts/smoke_terminal_waiting_decisions.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/examples/workspace_tab_smoke
ok real default TUI and another authenticated screen each deferred and resolved an exact notice, narrow IDs and input fences held
ok idle reconnect retained decisions; a lost receipt kept d/r disabled, another screen still updated the same live view, and ordinary input recovered
ok the three exact waiting decisions persisted across a real server restart
$ env PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 /tmp/soda-notification-followup-fixed-lpogj3bw/checkout/scripts/smoke_desktop_notice_open.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda-desktop-assistant /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda-desktop-webview
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /tmp/soda-notification-followup-f" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[18]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /tmp/soda-notification-followup-f" label="kernel")
dbus-daemon[18]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=33 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 51
dbus-run-session: ignoring unknown child process 60
dbus-run-session: ignoring unknown child process 169
dbus-run-session: ignoring unknown child process 271
dbus-run-session: ignoring unknown child process 278
dbus-run-session: ignoring unknown child process 386
ok GTK opened waiting and deferred rows on demand with exact IDs and an independent login; either window closed without the other
ok late confirmation started no WebView after resolution, PTY input, a new run, a replaced socket or GTK closure
ok a revoked session started no WebView, and GTK reported a missing or unsuccessfully exited companion
$ env PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 /tmp/soda-notification-followup-fixed-lpogj3bw/checkout/scripts/smoke_desktop_notice_browser.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda-desktop-assistant
dbus-daemon[151088]: Cannot setup inotify for '/root/.local/share/dbus-1/services'; error 'Permission denied'

Running 1 test using 1 worker

(node:151165) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/notifications.spec.ts:1071:1 › served Vue decisions update the native GTK notification window
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.portal.Desktop' requested by ':1.0' (uid=0 pid=151203 comm="/home/asaomaro/.cache/ms-playwright/chromium-1243/" label="kernel")
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.portal.Documents' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.a11y.Bus' requested by ':1.2' (uid=0 pid=151203 comm="/home/asaomaro/.cache/ms-playwright/chromium-1243/" label="kernel")
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.PermissionStore' requested by ':1.3' (uid=0 pid=151294 comm="/usr/libexec/xdg-document-portal" label="kernel")
dbus-daemon[151088]: [session uid=0 pid=151088] Successfully activated service 'org.a11y.Bus'
dbus-daemon[151088]: [session uid=0 pid=151088] Successfully activated service 'org.freedesktop.impl.portal.PermissionStore'
dbus-daemon[151088]: [session uid=0 pid=151088] Successfully activated service 'org.freedesktop.portal.Documents'
Ignoring invalid max threads value 4294967295 > max (100000).

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.202: Choosing gtk.portal for org.freedesktop.impl.portal.Lockdown as a last-resort fallback

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.202: The preferred method to match portal implementations to desktop environments is to use the portals.conf(5) configuration file
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.desktop.gtk' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")

(xdg-desktop-portal-gtk:151321): Gtk-WARNING **: 08:41:28.214: cannot open display: :0
dbus-daemon[151088]: [session uid=0 pid=151088] Activated service 'org.freedesktop.impl.portal.desktop.gtk' failed: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.237: No skeleton to export

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.238: Choosing gtk.portal for org.freedesktop.impl.portal.FileChooser as a last-resort fallback
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.desktop.gtk' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")

(xdg-desktop-portal-gtk:151335): Gtk-WARNING **: 08:41:28.248: cannot open display: :0
dbus-daemon[151088]: [session uid=0 pid=151088] Activated service 'org.freedesktop.impl.portal.desktop.gtk' failed: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.251: Failed to create file chooser proxy: Error calling StartServiceByName for org.freedesktop.impl.portal.desktop.gtk: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.251: No skeleton to export

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.251: Choosing gtk.portal for org.freedesktop.impl.portal.AppChooser as a last-resort fallback
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.desktop.gtk' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")

(xdg-desktop-portal-gtk:151351): Gtk-WARNING **: 08:41:28.264: cannot open display: :0
dbus-daemon[151088]: [session uid=0 pid=151088] Activated service 'org.freedesktop.impl.portal.desktop.gtk' failed: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.266: Failed to create app chooser proxy: Error calling StartServiceByName for org.freedesktop.impl.portal.desktop.gtk: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.266: No skeleton to export

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.266: Choosing gtk.portal for org.freedesktop.impl.portal.Print as a last-resort fallback
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.desktop.gtk' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")

(xdg-desktop-portal-gtk:151358): Gtk-WARNING **: 08:41:28.277: cannot open display: :0
dbus-daemon[151088]: [session uid=0 pid=151088] Activated service 'org.freedesktop.impl.portal.desktop.gtk' failed: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.280: Failed to create print proxy: Error calling StartServiceByName for org.freedesktop.impl.portal.desktop.gtk: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.280: No skeleton to export

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.280: Choosing gtk.portal for org.freedesktop.impl.portal.Notification as a last-resort fallback
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.desktop.gtk' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")

(xdg-desktop-portal-gtk:151364): Gtk-WARNING **: 08:41:28.294: cannot open display: :0
dbus-daemon[151088]: [session uid=0 pid=151088] Activated service 'org.freedesktop.impl.portal.desktop.gtk' failed: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.297: Failed to create notification proxy: Error calling StartServiceByName for org.freedesktop.impl.portal.desktop.gtk: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.297: No skeleton to export

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.297: Choosing gtk.portal for org.freedesktop.impl.portal.Inhibit as a last-resort fallback
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.desktop.gtk' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")

(xdg-desktop-portal-gtk:151366): Gtk-WARNING **: 08:41:28.311: cannot open display: :0
dbus-daemon[151088]: [session uid=0 pid=151088] Activated service 'org.freedesktop.impl.portal.desktop.gtk' failed: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.313: Failed to create inhibit proxy: Error calling StartServiceByName for org.freedesktop.impl.portal.desktop.gtk: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.313: No skeleton to export

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.313: Choosing gtk.portal for org.freedesktop.impl.portal.Access as a last-resort fallback
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.desktop.gtk' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")

(xdg-desktop-portal-gtk:151368): Gtk-WARNING **: 08:41:28.327: cannot open display: :0
dbus-daemon[151088]: [session uid=0 pid=151088] Activated service 'org.freedesktop.impl.portal.desktop.gtk' failed: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.330: Failed to create access proxy: Error calling StartServiceByName for org.freedesktop.impl.portal.desktop.gtk: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.330: No skeleton to export
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.desktop.gtk' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")

(xdg-desktop-portal-gtk:151375): Gtk-WARNING **: 08:41:28.345: cannot open display: :0
dbus-daemon[151088]: [session uid=0 pid=151088] Activated service 'org.freedesktop.impl.portal.desktop.gtk' failed: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.desktop.gtk' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")

(xdg-desktop-portal-gtk:151377): Gtk-WARNING **: 08:41:28.358: cannot open display: :0
dbus-daemon[151088]: [session uid=0 pid=151088] Activated service 'org.freedesktop.impl.portal.desktop.gtk' failed: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.360: Failed to create access proxy: Error calling StartServiceByName for org.freedesktop.impl.portal.desktop.gtk: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.360: No skeleton to export

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.380: Choosing gtk.portal for org.freedesktop.impl.portal.Account as a last-resort fallback
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.desktop.gtk' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")

(xdg-desktop-portal-gtk:151380): Gtk-WARNING **: 08:41:28.392: cannot open display: :0
dbus-daemon[151088]: [session uid=0 pid=151088] Activated service 'org.freedesktop.impl.portal.desktop.gtk' failed: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.394: Failed to create account proxy: Error calling StartServiceByName for org.freedesktop.impl.portal.desktop.gtk: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.394: No skeleton to export

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.394: Choosing gtk.portal for org.freedesktop.impl.portal.Email as a last-resort fallback
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.desktop.gtk' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")

(xdg-desktop-portal-gtk:151382): Gtk-WARNING **: 08:41:28.405: cannot open display: :0
dbus-daemon[151088]: [session uid=0 pid=151088] Activated service 'org.freedesktop.impl.portal.desktop.gtk' failed: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.407: Failed to create email proxy: Error calling StartServiceByName for org.freedesktop.impl.portal.desktop.gtk: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.407: No skeleton to export

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.407: Choosing gtk.portal for org.freedesktop.impl.portal.DynamicLauncher as a last-resort fallback
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.freedesktop.impl.portal.desktop.gtk' requested by ':1.1' (uid=0 pid=151287 comm="/usr/libexec/xdg-desktop-portal" label="kernel")

(xdg-desktop-portal-gtk:151384): Gtk-WARNING **: 08:41:28.416: cannot open display: :0
dbus-daemon[151088]: [session uid=0 pid=151088] Activated service 'org.freedesktop.impl.portal.desktop.gtk' failed: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.418: Failed to create dynamic_launcher proxy: Error calling StartServiceByName for org.freedesktop.impl.portal.desktop.gtk: Process org.freedesktop.impl.portal.desktop.gtk exited with status 1

(/usr/libexec/xdg-desktop-portal:151287): xdg-desktop-portal-WARNING **: 08:41:28.418: No skeleton to export
dbus-daemon[151088]: [session uid=0 pid=151088] Successfully activated service 'org.freedesktop.portal.Desktop'
dbus-daemon[151443]: Activating service name='org.a11y.atspi.Registry' requested by ':1.1' (uid=0 pid=151442 comm="/usr/bin/python3 /tmp/soda-notification-followup-f" label="kernel")
dbus-daemon[151088]: [session uid=0 pid=151088] Activating service name='org.gtk.vfs.Daemon' requested by ':1.8' (uid=0 pid=151441 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[151443]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[151088]: [session uid=0 pid=151088] Successfully activated service 'org.gtk.vfs.Daemon'
  1 passed (6.1s)
A connection to the bus can't be made
$ cd /tmp/soda-notification-followup-fixed-lpogj3bw/checkout/web && env SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/soda SODA_TEST_SODACTL_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/release-4ae2e140/sodactl SODA_TEST_CODEX=/home/asaomaro/.codex/packages/standalone/releases/0.172.0-x86_64-unknown-linux-musl/bin/codex node /workspaces/sodashiitsu-rust/web/node_modules/@playwright/test/cli.js test --config playwright.config.ts notifications.spec.ts

Running 12 tests using 1 worker

(node:151585) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/12] tests/notifications.spec.ts:123:1 › served Vue shares a durable decision and cannot revive it from an older browser reply
[2/12] tests/notifications.spec.ts:225:1 › served Vue switches notification authority across the real OpenSSH scope
[3/12] tests/notifications.spec.ts:396:1 › served Vue rejects a buffered decision after the same pane starts a replacement run
[4/12] tests/notifications.spec.ts:432:1 › served Vue ignores an old live event when selecting the same workspace again
[5/12] tests/notifications.spec.ts:488:1 › served Vue never replays a held decision into a newly authenticated connection
[6/12] tests/notifications.spec.ts:526:1 › served Vue keeps the same connection after an old notification subscription times out
[7/12] tests/notifications.spec.ts:705:1 › served Vue delivers new waiting reports according to pane visibility and browser permission
[8/12] tests/notifications.spec.ts:840:1 › served Vue caps both waiting-notification routes and isolates an old watch on the same socket
[9/12] tests/notifications.spec.ts:974:1 › served Vue restores deferred history without redelivery after reload
[10/12] tests/notifications.spec.ts:1005:3 › served Vue rejects an invalidated notice after final confirmation with another tab zoomed
[11/12] tests/notifications.spec.ts:1005:3 › served Vue opens the current notice after final confirmation with another tab zoomed
[12/12] tests/notifications.spec.ts:1071:1 › served Vue decisions update the native GTK notification window
  1 skipped
  11 passed (1.5m)
smoke: pass (exit 0, 9 本)
```
