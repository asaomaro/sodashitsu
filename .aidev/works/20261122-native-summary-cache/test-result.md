# テスト結果 · 要約用の会話読み取りと保存

## 実行したもの

候補 `06c514ec` をソース作業ツリーから離れた `/tmp/soda-native-live-external-omw5fkrr/worktree` に固定し、`./scripts/smoke --summary-cache` でリリースを検証した。Rust 79件、要約14件、通常会話10件の合計103実行が成功した。配布 `soda` と `sodactl` で通常会話と実OpenSSHも確認した。

## 受け入れ基準ごとの判定

- AC1 pass。Claude CodeとCodexの実JSONLの役割・行位置・Cursorを照合し、除外行、50ページ・50MiB・100,000 UTF-16単位の境界、同名別ファイル、親ディレクトリの交換を個々に試した。二つの有効な枠を確認し、取消が開いたFDの読み取りに伝わっても、そのIOが終わる前には枠を返さないことを確認した。
- AC2 pass。同じ記録と設定の再利用、既読位置からの追記、除外だけの場合の本文維持とCursor更新、次の本文、設定変更・明示的な作り直しを試した。別記録・切詰めで既存結果の利用を拒否した。
- AC3 pass。実run終了・現行報告の変更・ログアウト・同名ログの交換・呼出し元の取消を、保存の許可前と結果の公開前で保留し、ディスクと応答を別々に観測した。カーネルの書込み失敗で旧バイト列を維持する。置換後に共有読取り枠が満杯の場合は結果不明として通知し、二つの実WebSocketの読み取りを解放してから置換済み本文を確認した。同じRust設定と実ファイルでサーバーを再起動し、新しいrunに同じClaude/Codexの会話が報告された時だけ保存済み結果を取得した。

## 失敗の証跡

この固定リリース検証では失敗が発生していない。実装工程で意図して崩した負対照と原ログは `review.md` に記録した。

## 起動確認

```text
smoke: 20261122-native-summary-cache
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --summary-cache

running 79 tests
...............................................................................
test result: ok. 79 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.26s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 14 tests
..............
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 1123 filtered out; finished in 1.65s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 1127 filtered out; finished in 4.56s
ok isolated OpenSSH: A and B records, stale scope closed before body, fresh B context
$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 3 本)
```

## 再レビュー修正後の固定リリース

候補 `3b4c7e76` はReader 79件、要約15件、既存会話10件の合計104実行が成功した。初回と同じ3コマンドの起動確認が成功し、固定worktreeの変更は0件。二つの修正の負対照と最終独立再レビューは `review.md` に記録した。

```text
smoke: 20261122-native-summary-cache
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --summary-cache

running 79 tests
...............................................................................
test result: ok. 79 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.26s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 15 tests
...............
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 1123 filtered out; finished in 1.62s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 1128 filtered out; finished in 4.53s

ok isolated OpenSSH: A and B records, stale scope closed before body, fresh B context
$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 3 本)
```

## 未検証の穴

専用モデルのプロセス起動、利用者向けの要約操作と通知配信、Vue・TUIの要約、Linux以外の実機検証は後続の受け入れ範囲。既存の会話WebSocketとCLIを配布版で起動し、要約作業の内部は制御された実run・ファイル・状態ディレクトリで確認した。
