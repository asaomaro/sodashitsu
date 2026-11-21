# テスト記録 · GitHub Copilot CLIのペイン別利用状況

## T2の対照試験

取消と集計採用を順序付けるガードを外すと、取消済みの候補で保存済みの位置が進んだ。同じ試験はガードを戻して通過した。

```text
test source::copilot_usage::tests::copilot_usage_cancellation_retains_the_last_committed_scan ... FAILED
called `Result::unwrap_err()` on an `Ok` value: ()
assertion `left == right` failed
  left: 255
 right: 170
```

## T3の対照試験

機器のrealmとrunを残したまま、送信キューに入った利用状況の応答をBの物理送信前で止め、報告するセッションを交換した。物理送信で報告の照合を外すと旧WSへ返信ID 3が届いた。ガードを戻すと旧WSのID 3は届かず、同じ機器realmで現在の集計を取得した。

```text
assertion `left != right` failed: a retired B socket sent a protected usage result
  left: Number(3)
 right: 3
```

## 配布版試験R1の失敗

`d04d5dfc` の同一サイズ書き換えfixtureで、検証印の外を書き換えた要求が古い累計を返した。

```text
test source::copilot_usage::tests::copilot_usage_checks_append_checkpoints_and_rebuilds_on_observed_rewrites ... FAILED
assertion `left == right` failed
  left: 28
 right: 36
test result: FAILED. 70 passed; 1 failed
smoke: fail (exit 101, 9 本)
```

この環境の隔離した同サイズ書き換え1000回では、mtime・ctime・inodeの全観測値が同じ書き換えが936回あった。今回のfixtureは両検証範囲の外側を書き換えるため、この条件では変更を識別できない。再集計の試験はファイルの観測時刻を明示変更して確認し、観測できる条件を設計と利用文書に記した。修正後のローカル対象8件は成功した。

## 配布版試験R2の失敗

`8896a049` ではCopilotの更新・読み取り・物理切断と、既存Claude CodeとCodexの利用状況は通過した。既存の会話smokeで、Aを停止した後の隔離SSH fixtureの終了確認が失敗した。

```text
File "scripts/smoke_agent_conversation.py", line 161, in main
    assert not peer.errors
AssertionError
smoke: fail (exit 1, 9 本)
```

同じ確定コミットと配布バイナリで既存会話smokeを2回個別に再実行し、両方でA/Bの本文、旧scopeの切断、新接続と終了確認が通った。生じた異常の詳細は再現せず、コードを変えずに同じ確定コミットの起動確認一式を再実行する。

## 配布版の実行結果

確定コミット `8896a049` の再実行はLinuxの隔離worktreeで成功した。プロトコル1、利用記録71、サーバー利用状況9、会話11、プレビュー8。サーバーの利用状況と会話に同じ機器試験が1件あるため、重複を除くと99件成功、失敗0。プレビュー用の外部起動fixtureはこのフィルター試験ではignore1件。ブリッジの範囲は実OpenSSHと実機器APIでも確認した。

- AC1: pass。現在のCopilot報告から通常入力100、出力30、キャッシュ読み35・書き15、推論7、総数180、context 50/100、AIC 0.15、プレミアム7、ISO時刻の変換を確認した。未記録のAIC・プレミアムは省き、明示プレミアム0を返した。
- AC2: pass。1MiBちょうどの行と上限を越える行、4MiB境界、完結行の重複無しを確認した。累計121、180、追記後243、512MiBで完結する行と境界を越える行、改行不足での待機、交換17、短縮11、同サイズで観測できる書き換え、別UUIDとリンク拒否、処理中を含む64件の枠を検証した。
- AC3: pass。Aの通常HTTP・WSで180、同じUUIDの選択BのWSで97。元のB応答を保留した実SSH切断で旧WSに数値無し、再接続後はBの現在値。実Bのmuxの書込み直前、同じrunの報告を替えた場合と、WS資格・realmを個別に失効した場合も確認した。異なる2記録の保留中に第三を拒否し、枠回収後は再試行できた。Copilot会話の本文、転送と予約PTY入力の拒否、通常のClaude Code・Codex利用状況、機器HTTPの利用状況拒否を回帰確認した。

## 起動確認

```text
ok Copilot usage HTTP and local WS: AIC and checkpoint, one-time completed append
ok Copilot usage OpenSSH: same UUID is distinct A/B data, old scope did not receive B's number
native agent usage smoke passed: actual PTYs and hooks, two providers, current reports, private numeric replies, read-only logs, old run and restart
ok Copilot local: both official keys, exact 101-message checkpoints, export and PTY input refused
ok isolated OpenSSH: A and B records, stale scope closed before body, fresh B context
smoke: pass (exit 0, 9 本)
```

## 確認範囲

隔離Linuxサーバーと公式形式のfixture。Copilotのアカウントやプロバイダーへの接続、UIでの利用状況表示、他エンジンはこの受け入れの対象外。同じinodeへの追記を前提に有限の検証印を使う。観測できない手動書き換えの検出範囲は設計と利用文書に記した。
