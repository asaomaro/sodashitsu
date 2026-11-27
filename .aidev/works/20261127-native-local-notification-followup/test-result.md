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
