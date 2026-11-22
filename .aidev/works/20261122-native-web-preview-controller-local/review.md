# 独立点検 · 操作WSからのローカルWebプレビューヘルパー

## 要件

- R1 should。直接開始の実TCPとHost/Origin、二種類の転送ヘッダーと、確認中の割当て0件を記した。
- R1 should。最初の予約からの上限、期限の等号、組違いで拒否した後も元の証明を消費できることを記した。
- R1 should。独立した枠境界、回収中の保持、枠超過後の同じ証明と重複開始の同じ割当てを記した。
- R1 should。準備通知の保留、実TCPと上流の回収、独立した表示とPTY、手動の実ブラウザーとSSHのケースを分けた。

R2の残指摘は0件。

## 設計

- R1 must。同一PCの重複、同じ証明の二重消費、別に発行した正しい証明での合流を区別した。
- R1 should。予約時の固定期限、bind後と公開直前の現行確認、失敗時の回収を記した。
- R1 should。停止の成功は物理回収完了、同じ回収の重複は待機、存在しなければnot_foundと定義した。
- R1 should。Ready保留で取消、元WS終了、ログアウト、稼働後の同じ試行を分けた。

- R2 should。既存開始への合流も表の中で証明を一度だけ消費し、新規枠は使わないと定義した。

## 構造設計

- R1 should。証明本文の物理送出、管理WSの現在資格付きの公開結果を図に分けた。
- R1 should。資格を保護した予約と消費、同期停止、表の外の実回収、枠を返す時点を明記した。
- R1 should。Ready前の四つの失効、旧成功と物理回収、別WS・PTYの継続を対応付けた。

- R2 should。停止の成功は回収済みのinstanceと現行の元WSで公開し、今も表にあることを要求しない。

## タスク

- R1 should。転送ヘッダーがあれば直接開始の資格だけを外し、証明の受付は維持する。
- R1 should。GETの物理write保留、元表示やrunの失効、旧本文拒否とTCP終了の順序を定めた。
- R1 should。閉鎖保留中の枠超過と回収後の同じ証明による開始を同じ試行にした。
- R1 should。別上流と同じPTY子の応答を元WS終了の前後で見る。

R2の残指摘は0件。

## タスク点検ログ

### T1

独立点検R1の残指摘は0件。プロトコル28件、実IPv4・IPv6のTCPと既存の内部Originを含むサーバー試験3件が通過した。正規Originと物理portの一致、重複と転送ヘッダーを個別に確認した。証明・直接開始の資格を使うディスパッチはT4。

### T2

- R1 must。元の管理WebSocketが生きていても、プレビュー専用リースを閉じた時点で証明を拒否する。物理writeを既存のプレビュー所有者のゲートで保護する。
- R1 should。同じ表示を維持するプロジェクト設定の変更を証明の失効に使わない。既存のプレビューのスコープ検証を共有した。

R2の残指摘は0件。証明待受11件、現行表示・手動接続・両方の失効で実GETを保留した回帰17件、期限の等号の1件が通過した。元の物理writeの枠と永続状態はこのタスクで増やしていない。

以下は、呼出し元の保護だけ、または通常WSの資格への差し替えだけを行った負対照。両ファイルは `cmp` で元と一致させ、復元したビルドで対象試験を再実行した。

#### fence

```text
   Compiling sodashitsu-preview-helper v0.1.0 (/workspaces/sodashiitsu-rust/crates/preview-helper)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.85s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-preview-helper/748a5818a6aed9e8/out/sodashitsu_preview_helper-748a5818a6aed9e8)

running 1 test
test probe::tests::external_authority_is_held_at_the_actual_response_write ... FAILED

failures:

---- probe::tests::external_authority_is_held_at_the_actual_response_write stdout ----

thread 'probe::tests::external_authority_is_held_at_the_actual_response_write' (967842) panicked at crates/preview-helper/src/probe/tests.rs:483:5:
the revoked owner sent proof bytes
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    probe::tests::external_authority_is_held_at_the_actual_response_write

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 43 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-preview-helper --lib`
```

#### lease

```text
   Compiling sodashitsu-preview-helper v0.1.0 (/workspaces/sodashiitsu-rust/crates/preview-helper)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1m 27s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/7850ff79d691a5e2/out/sodashitsu_server-7850ff79d691a5e2)

running 1 test
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_controller_preview_lease_closure_fences_the_real_proof_write ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_controller_preview_lease_closure_fences_the_real_proof_write stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_controller_preview_lease_closure_fences_the_real_proof_write' (970295) panicked at crates/server/src/runtime/panes/tests/preview_helper_ws.rs:697:5:
the revoked display sent old proof bytes
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_controller_preview_lease_closure_fences_the_real_proof_write

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1103 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3

- R1 must。Locatorの `.localhost` 名から実ポートを取り出し、確認の実IPv4待受へ接続するように試験を直した。失敗時の原ログは `/tmp/soda-native-preview-controller-t3-retirement-rerun.log`。
- R1 should。八つの実ヘルパーを開始し、実転送TCP待受がまだ開いている回収中に、九件目を有効な証明付きで送って枠超過を確認した。物理回収と停止の完了後に同じ証明で開始できた。

R2の残指摘は0件。表の枠・期限・再利用の4件、実リスナーと表示取消・リース閉鎖の4件が成功した。ログは `/tmp/soda-native-preview-controller-t3-table-r2.log` と `/tmp/soda-native-preview-controller-t3-physical-r2.log`。通常管理WSへの公開はT4。

### T4

- R1 must。起動成功を書こうとして詰まったときも、同じ操作WSから停止を受け付ける。最初の実TCP書込みを保留し、停止を受け付けて古い成功を送らず接続を閉じることを確認した。既にWebSocketライブラリに渡ったフレームを残したまま別の返信を送れないため、その場合は接続を閉じる。
- R1 should。エラーを、既存の `preview_not_found` と `authentication_required` に合わせて仕様へ記載した。
- R2 must。最初の書込みが詰まった際、同じ接続の `preview_unwatch` も既存のHub経路で受け付ける。取消処理を待つ間はWebSocketを読み書きせず、旧応答を送らない。対象を絞った独立再確認の残指摘は0件。

最初の実TCP書き込みの停止と表示取消、準備通知の直前の4種の取消、証明の単回使用を含め13件が成功した（`/tmp/soda-native-preview-controller-t4-unwatch.log`）。送信保留後に受信を止める負対照では、停止が処理されず試験が落ちた（`/tmp/soda-native-preview-controller-t4-physical-negative.log`）。ソースを復元し対象試験を再実行した。

### T5

通常WebSocketの開始から実上流SSEとアプリWebSocketを開けた。停止、表示取消、元WS終了、ログアウトの各ケースで上流と待受が終了し、別ログインのアプリと同じPTY子の入出力が前後とも継続することを確認した。T4を含む13件の成功は `/tmp/soda-native-preview-controller-t4-unwatch.log` にある。新しい `--preview-controller-local` の固定リリースはtest工程で確認する。

## 最終独立レビュー R1

確定 `af05008d` の実装とリリース検証を点検した。実TCPの追加証跡と二つの開始・停止条件を修正する。

- [must] 表示IDをまだ照合していない保留の開始・確認と停止を連続で受けると、別接続や失効した表示にも停止成功を返す。保留を取り消し、実際の所有する予約がある場合にだけ成功を返す。 [conv:-]
- [should] 内部ヘルパーのリースが失効して物理回収が続いている間も開始成功が出せる。開始成功と重複開始の公開に既存の割当て・内部リースの証明を使用する。 [conv:-]
- [should] 重複HostとOriginを実TCPのHTTPリクエストにして、通常WSアップグレードの手前で拒否したことを確かめる。 [conv:-]

所有が未確認のWS停止を拒否して保留を取り消す。開始成功は既存の内部リースと割当ての証明で検査し、内部リースを取り消した後の実リスナー回収中の成功を抑止した。重複Host/Originは同じ実TCPで単一のヘッダーと比べ、重複は初回のHTTP応答で拒否された。修正後の対象16件が成功した（`/tmp/soda-native-preview-controller-final-r1-fixes.log`）。

## 最終独立レビュー R2

停止の所有、公開前の内部ヘルパーの実リースと割当て、重複するヘッダーの実TCP拒否を確認した。復元後の対象16件と固定リリース196件、配布版の実Chromium・OpenSSH、三つの起動確認を照合した。残指摘は0件。
