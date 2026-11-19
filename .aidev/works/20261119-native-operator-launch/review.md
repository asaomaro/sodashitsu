# レビュー記録 — 引き受けた起動依頼を実行する

requirements、design、architecture、tasksをそれぞれ独立点検し、指摘は0件だった。現在の起動依頼の資格と実行結果の区別、保存と子の所有、上位計画への接続を確認した。

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

厳密な起動操作、手動の結果報告と実起動の分離、結果・引受値の応答制限、固定実行名と作業ディレクトリのFDを確認した。

### T2

CHECK: ok
FINDINGS: 0

引受と実接続の一致、枠の取得と回収、物理プロジェクトの照合、期限と終了、単一の結果の所有を確認した。

### T3 R1

CHECK: findings
FINDINGS: 1

- [should] 通常ペインと同じ `TERM=xterm-256color` を渡す。 — 根拠: `panes/operator_jobs.rs` と `panes/hub.rs` [conv:-]

### T3 R2

CHECK: ok
FINDINGS: 0

通常起動と依頼からの起動が同じPTY用の環境を使用すること、実PTYの確認で `TERM` も記録することを確認した。

### T4

CHECK: ok
FINDINGS: 0

起動の実バイナリ、既存の依頼確認、公開API、PTYの環境と終了を独立点検した。

### cross R1

CHECK: findings
FINDINGS: 1

- [must] 最終の物理照合からHubでの確定・OS起動までにパスを差し替えると、保持した旧ディレクトリのFDで起動できる。実起動直前の照合とその間の差し替え試験を追加する。 — 根拠: `panes/operator_jobs.rs` と `panes/owner.rs` [conv:-]

### T5

CHECK: ok
FINDINGS: 0

保持したディレクトリと現在のプロジェクトをOSの起動を行うブロックで照合する。起動確定後にパスを差し替えた試験で、以前と新しいプロジェクト双方の未起動を確認した。

### cross R2

CHECK: ok
FINDINGS: 0

台帳の物理照合から保持FD、Hubでの確定、実起動の最終照合、依頼の結果までを再確認した。差し替え後に新旧どちらからも起動しない実HTTP試験を照合した。

### 独立最終 R1

REVIEW: changes
FINDINGS: 3

- [must] 起動ペインの保存をHub全体で待つため、ほかのペインの入出力と停止が同じ保存の後まで待つ。 — 根拠: `panes/operator_jobs.rs` と `panes/hub.rs` [conv:-]
- [must] 変更なしと確定した保存失敗でも全体が停止し、操作元は `save_failed` を通常APIで照会できない。現在の保存済み状態を独立に確認できる場合と、保存結果が不明な場合を区別する。 — 根拠: `storage.rs`、`panes/hub.rs`、`caller.rs` [conv:-]
- [must] プロジェクトの最終照合とOS起動の間に、PTY準備がまだ存在する。子のexec準備に検査を置き、その間を再現する試験を追加する。 — 根拠: `panes/owner.rs` と `pty/src/linux/owned.rs` [conv:regression-negative-control]

### T6

CHECK: ok
FINDINGS: 0

保存を待つ間も既存ペインだけの有界な操作キューを処理する。トポロジーの保存と公開は同じHubの単一所有を維持する。

### T7

CHECK: ok
FINDINGS: 0

効果なし・後片付け完了・同一リースでの保存済み内容の一致がそろうときだけ通常運転を続ける。保存先の内容が異なれば停止する。実HTTPの両経路を確認した。

### T8 R1

CHECK: findings
FINDINGS: 1

- [should] 子の検査による不一致と、OSが自然に返したESTALEを別扱いにする。 — 根拠: `pty/src/linux/owned.rs` [conv:-]

### T8 R2

CHECK: ok
FINDINGS: 0

子の実行直前に設定パスと子の実cwdを検査し、不一致だけを専用のパイプで親へ通知する。通常の起動エラーと区別し、PTYの準備後に差し替えた実試験を確認した。

### T10 R1

CHECK: findings
FINDINGS: 1

- [must] 予約が主キューに入った後、実際の保存待ちが始まる前に共有キューへ入った先行端末操作を、保存待ちが塞ぐ。 — 根拠: `panes/mod.rs` と `panes/operator_jobs.rs` [conv:-]

### T10 R2

CHECK: findings
FINDINGS: 1

- [should] 最後の予約が終了し共有キューへ戻す時点で、別キューに先に受理した操作が残ると、新しく共有キューに届いた操作が追い越す。 — 根拠: `panes/operator_jobs.rs` と `panes/hub.rs` [conv:-]

予約を実際にキューに入れる処理と端末受付の振り分けを同一ロックで直列化した。最後の予約を閉じるときに受理済みの別キューの件数を確定させ、その分を共有キュー再開前に処理するよう追加修正した。追加修正の独立確認はタスク点検上限に従い最終再レビューへ含める。

### 独立最終 R2

REVIEW: changes
FINDINGS: 2

- [must] 保存失敗後の再読取で、開いた直後に状態ファイルが原子的に置き換わると、古いFDの一致だけで通常運転へ戻る。保存先の名前とリースを読み取り後に照合する。 — 根拠: `storage.rs` [conv:-]
- [should] 最後の予約が終わる境界の件数を確認する単体試験だけでは操作の追い越しを検出できない。実際の入力と停止を逆キューに受理し、処理順と入口・出口両方の負対照を記録する。 — 根拠: `operator_jobs.rs`、`http/work/operator/tests/launch.rs` [conv:regression-negative-control!]

### T11

CHECK: ok
FINDINGS: 0

安定読取に加え、現在の固定名とメタデータ、親の識別子、リースを再確認した。専用の試験ゲートで、回復用のFDを開いた後の原子的な置換を観測する。

### T12

CHECK: ok
FINDINGS: 0

保存完了と経路切替直後の二つのゲートで実WSの入力と実HTTPの停止が別キューへ受理されたことを観測する。先に受理された入力のバイト数と、後から受理された停止の子の回収を確認した。ゲートは試験ビルドでのみ使用する。

### T12 R2

CHECK: ok
FINDINGS: 0

停止は子へ停止を要求した時点で他の仕事を受け入れられるため、停止と入力の結果だけでは処理順の逆転を観測できなかった。先に実WS、次に実HTTPから文字列を受け、実PTYのシェルが受け取った二行の順序を検査する。

### 独立最終 R3

REVIEW: approve
FINDINGS: 0

R2の再読取りと運転再開の条件、実WSとHTTPで受理した入力が実PTYに届く順序、入口・出口・再読取りの負対照を確認した。厳密な受け入れ対応は5/5。隔離した配布用 `060b3ea` のRust809件と実起動1件が成功した記録および照合値を確認した。
