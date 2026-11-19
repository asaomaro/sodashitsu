# 検証記録 — 引き受けた起動依頼を実行する

## T1 型と準備

起動依頼の対象13件と、実作業ディレクトリと固定名を使う準備2件が通過した。起動に余計な実行名・ディレクトリを指定できず、失敗理由は定形。100件すべてに実起動のペインIDがある応答も48KiB以内だった。引数とtaskファイルのない準備、相対PATHの除外、実行名の削除、作業先の差し替え、保持したFDの同一性を確認した。

## T2 実行の所有

対象のRust9件が成功。同じ引受での再送、別画面からの拒否、2枠と回収、閉じたWebSocket、差し替えた物理ディレクトリ、所有者を失ったときの状態不明を確認した。

## T3 サーバーと実PTY

対象のRust16件が成功。実HTTPと通常WebSocketで引受資格と再送を確認した。新しいペインには通常シェルの構成を保存し、固定名の実プロセスのTTY、cwd、引数なし、ペインとrun、通常ログイン環境を除外した環境、TERM、PIDを観測した。起動確定前の画面切断は未起動の通常シェルを残し、確定後の切断は一度の起動まで進めた。別の通常タブを起動でき、先に閉じられた取り付け先から実子を回収した。実行名が無い場合、OSが起動を拒否した場合、通常再起動で保存済みペインが停止状態になり依頼が空になることも確認した。

通常タブを追加したあとテストが再度startして409を受けたため、追加時に起動したペインの状態を読み取る形に修正した。独立点検で指摘されたTERM差は、通常経路と同じ環境生成にまとめて再点検した。

## T4 独立プロセス

デバッグの実sodaで `smoke_operator_launch.py` と既存 `smoke_operator_requests.py` が成功。独立HOME・PATHで固定実行名を起動し、同じ引受の重複、実TTY・cwd・TERM・ID・PID、認証の非継承、設定済みペインの通常動作、実子の回収と再起動を観測した。

## T5 物理側の差し替え

Rust17件が通過。実HTTPで起動を引き受けて確定し、OS起動を待機させてプロジェクトの名前を変更し、元のパスに別ディレクトリを作った。どちらのディレクトリも起動せず、`project_changed` を返し、保存済みの通常ペインにrunが割り当たらないことを観測した。既存の拡張タスクには今回の実行直前照合を追加していない。

## 配布用ビルド

製品 `932a8f5` の隔離worktreeと専用HOMEで、正式 `aidev smoke 20261119-native-operator-launch` によりRust757件と実起動1本を確認。横断指摘の修正後、製品 `e1de441` の同じ条件でRust758件と実起動1本が成功した。追跡差分なし、設定の恒久46件を元のバイト列に復元した。[初回](external-operator-launch.json) [再検証](external-operator-launch-r2.json) [再検証の生出力](external-operator-launch-r2.log)

製品 `d5bd06b` から通常と同じTERMの設定、予約済みペインへの通常startの拒否を別々に外すと、実HTTPとPTYを観測する試験が意図した理由で失敗した。製品 `e1de441` から実起動直前のプロジェクト照合だけを外すと、差し替え試験が起動済みを観測して失敗した。差分を元に戻した。[TERMと予約の負対照](negative-operator-launch.json) [プロジェクトの負対照](negative-operator-launch-r2.json) [プロジェクトの生出力](negative-final-project-check.log)

## T6 保存中の別ペイン

対象Rust18件が成功。実際のペイン保存をワーカーで待機させたまま、別の実WebSocketで端末を購読し、5バイトを入力し、実HTTPの停止で子の回収を確認した。状態ファイルのバイト列が保存前のままであることを確かめてから待機を解除し、依頼のエージェント起動が続くことを確認した。初回の停止試験は通常APIの `stopped` と `exit` を別の状態欄と取り違えたため修正した。初回全体で別の対象試験に409が一度あり、単体と修正後の全対象再実行では再現しなかった。

## T7 確定的な保存失敗

対象Rust20件が成功。実際の書込みを期限の5秒より長く待機させ、変更なしで終わったあと実HTTPから `save_failed` を照会した。状態ファイル、既存ペインとrun、次の起動依頼が使える状態を確認した。試験用に以前の保存内容と異なるファイルが置かれた場合は書き換えず、サーバーが停止状態に移ることも確認した。実際の同時保存と試験の一覧読取りが競合すると一時的な409を受けることをスタックから確認し、試験と実起動のポーリングでその読取りだけを再試行するよう修正した。

## T8 子プロセスでの最終照合

子の起動直前に保持FDのディレクトリ、設定パスの参照先、実cwdが一致することを確認する。PTYの準備後に差し替える実試験を含むPTY38件、サーバーの対象20件が成功した。差し替え検出は専用パイプの通知を使うため、通常のOS起動エラーをプロジェクトの変更と誤分類しない。

正式配布用 `e9608fa` の初回再検証では、既存のプロセス観測試験が `/proc/PID/exe` の名前が変わった直後の一回の観測で `Limit` を返し、PTY単体31件成功・1件失敗で停止した。対象の試験で端末echoを無効にし、execした `cat` が実際のTTYから読んだマーカーを出力してからプロセスを観測するよう修正した。Linux実機の限定release試験が成功した。[失敗の実出力](external-operator-launch-r3.log) [検証情報](external-operator-launch-r3.json)

```text
linux::observation::tests::same_pid_exec_changes_agent_identity_but_keeps_the_owned_root_pin --- FAILED
called `Result::unwrap()` on an `Err` value: Limit
test result: FAILED. 31 passed; 1 failed
```

隔離した `3ed40e1` ではPTYの全件が通った。サーバー試験は既存の共有32枠の試験が、新しく独立した既存ペインの操作が平常時も通る違いを検出した。起動用の保存中だけ端末の別キューを使い、通常の受付は以前の共有キューへ戻す。

```text
runtime::tasks::hub_tests::shared_hub_queue_32_busy_keeps_prepared_task_ready_and_auth_path_intact --- FAILED
assertion failed: authenticated_busy
test result: FAILED. 719 passed; 1 failed
```

## T10 平常時の共有枠

既存の共有32枠の試験と、起動用の保存を実際に待つときの別ペインの購読・入力・停止を両立した。先行する通常の保存と後続の起動用保存を別の実ゲートで止め、起動予約の先行を確認したうえで実WebSocketの購読を受付した。実保存が止まったまま、購読が応答した。最後の予約が戻るときに、先に受理済みの別キューの件数だけを処理してから共有キューを再開する試験も加えた。対象Rust22件と既存の共有枠1件が成功した。

## 最終再レビューの配布用起動

`473ad29` を隔離worktreeに固定し、恒久の `--operator-launch` を正式なaidev smokeで実行した。PTY38件、タスク35件、サーバーとruntime729件のRust802件、実起動1本が成功した。共有32枠を維持する試験も通り、追跡差分なしと恒久47設定の元のバイト列を確認した。[再検証の生出力](external-operator-launch-r5.log) [検証情報](external-operator-launch-r5.json) [共有32枠の修正前](external-operator-launch-r4.log)

最終R1の対策を個別に外した。保存中の別キューを塞ぐと実WebSocket購読がタイムアウトし、変更なしの保存失敗の扱いを止めるとAPIが途中で切断された。PTY準備後の子の照合だけを外すと以前のプロジェクトで実行された。隔離差分はいずれも復元した。[保存待ち](negative-save-blocking-live-queue.log) [保存失敗](negative-save-recoverable-effect.log) [子プロセスの照合](negative-pty-child-directory-guard.log) [検証情報](negative-operator-launch-r3.json)

## R2指摘の再検証

- `2fa4aa2` の隔離配布用R6で、Rust 804件と実起動1件が通った。現行の状態ファイルを開いた後の置換を試験し、ファイルとリースを照合して停止することを確認した。 [記録](external-operator-launch-r6.json)
- 入口と出口を独立に再現した。入口では振り分けを外すと、実WSの購読が先行する通常編集の保留中に別キューへ受理されず、受理の検査が失敗した。修正後は受付に続き、起動の保存中にも購読が完了した。出口では受理順の処理をしないと、実PTYの順序が `shared → live` へ逆転した。再読取りで安定性と名前の照合を外すと、切り離した古いFDの内容で通常運転へ戻り、停止の検査が失敗した。 [記録](negative-operator-launch-r4.json) [入口](negative-operator-queue-entry.log) [出口](negative-operator-queue-exit.log) [再読取](negative-operator-recovery-detached-file.log)
- 最初の出口試験は、後から受理した非同期停止が処理を追い越しても通った。シェルが読んだ二行を比較する試験へ改めた。 [参考ログ](negative-operator-queue-exit-uninformative.log)
- `943f676` のR7では並行開発の画像上限試験が、上限超過の早期拒否後も本文を送り続けて `BrokenPipe` になった。サイズを宣言した時点のHTTP 413を直接読む試験へ修正した。 [R7失敗](external-operator-launch-r7.log)
- `060b3ea` のR8はRust 809件（PTY 38、tasks 35、server 729＋runtime 7）と実バイナリの起動1件が成功した。隔離作業ツリーの追跡差分は空で、恒久smoke設定48本をバイト一致で復元した。 [R8記録](external-operator-launch-r8.json) [生出力](external-operator-launch-r8.log)
