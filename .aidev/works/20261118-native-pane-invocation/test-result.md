# テスト記録

## T1 ローカルプロトコル

JSON機能有効のprotocol試験は17件完了。新しい3件と既存JSON9件、端末フレーム5件。既定機能を無効にした試験でも端末フレーム5件が成功した。プロトコルは一行のUTF-8、1024バイト、厳密な版・操作・UUID・認証材・応答に限定する。成功と定型拒否に認証材は含まれない。

改行込みの長さ上限と重複キー拒否を個別に外してビルドし、指定の拒否試験で失敗を確認した。ソースは `t1-negative.sha` のSHA-256へ完全復元済み。生出力は `t1-negative-line.log`、`t1-negative-duplicate.log`。

## T2 Linux runtime

実 Unix peer の一致・不一致をソケットの対で確認した。実サーバーの二つの起動端末から得た資格を使い、A の現在の run だけに成功し、A の資格で B を照会すると拒否した。別OSユーザーのプロセスは使わず、実資格を異なる期待UIDへ照合した。改行なし1024バイトを拒否。PTYの内部制御受付が閉じた場合、通常停止、同一ペインの新runで旧資格が失効した。起動途中の故障でbind済みアドレスが閉じ、同じstateで再起動できる試験を既存のbridge起動fixtureに追加した。

実ファイル保存のゲートでHubを停止し、ソケット切断と期限切れを検証した。さらにソケットの応答先の消失に依存せず、応答先を維持したまま切れた期限で照会が行われないことを確認した。繰り返す切断で仕事の枠が16に留まり、回収後に全枠が戻る。部分入力を持つソケットもサーバー停止後は閉じる。正例と同じ実PTY Aから対象だけを替えたCLIはローカルのdebug実バイナリで成功し、独立worktreeのrelease検証はT4で記録する。

## T3 sodactl

CLI は55件が通過。新しい3件では明示フラグの受付と曖昧な引数の拒否、実kernel UID不一致時には要求送信前に停止する点、相関しないrun、余剰行、上限超過、返答後も接続を閉じない相手に対する絶対期限を検証。既存CLIのパッケージ・認証・読み取り結果を含む回帰も成功した。Sodaとsodactlのdebug実バイナリを使う二つの端末の正例と、実端末からの別ペイン・不正環境・追加引数の拒否が通過した。

## T4 起動確認の実装とローカル実行

二つの実PTYからそれぞれ `sodactl pane status --current` を起動し、AからAへ成功した認証材のままBのIDを指定すると拒否することを確認。試験用ログイン値と古いペイン変数をサーバー環境に含め、端末側では一般ログイン値の非継承と正しい現行値を確認した。16接続を部分入力で占有した間も通常HTTPとB端末内での要求処理・返答が通り、期限後に17番目の照会が通った。新runと通常再起動、終了後のプロセスと受け口の回収、HTTP/実ブリッジからの拒否、通常CLI認証経路を確認。サーバー回帰はライブラリー611と統合23の634件、CLI55件がdebugで成功。独立環境のreleaseと負対照はtest工程で記録する。

## 受け入れ照合

| 基準 | 観測した証拠 |
| --- | --- |
| AC1 | 二つの実PTYのCLIが異なる同時runを返し、ログイン情報は端末へ継承されなかった。 |
| AC2 | 実Unix資格の一致/不一致、真正なA環境で対象だけをBへ替えた拒否、欠落と偽アドレス、停止と新runへの旧run資格、応答の相関と出力を確認した。 |
| AC3 | 起動失敗と通常停止後の抽象ソケット閉鎖、実子の回収、通常再起動と以前のUUID、通常の認証ログインと実ブリッジを確認した。 |
| AC4 | 16接続の占有中に別PTYの実入力処理、通常HTTP、枠の回収を確認した。実ファイル保存を止めて待ち行列に入れた照会を切断し、別の照会は応答先を維持したまま期限を切らせた。いずれもペインを参照せず、保持した枠は回収された。 |
| AC5 | 入力操作を名乗る要求、通常HTTPと実terminal-clientブリッジからの要求、不正なCLI引数が拒否され、通常HTTP専用のCLI入口は続けて利用できた。 |
| AC6 | 独立worktreeの実ビルドと負対照の記録、独立点検、利用手順を参照。 |

## 未検証の穴

別 UID で起動したプロセスを相手にする運用試験は行っていない。入場と発呼の両方で、実カーネルの Unix 接続資格に異なる期待値を与えて照合した。macOS・Windowsの実行、正式なPSS/CPU比較、後続のローカル操作は上位の移行で扱う。

## 負対照

T1 の上限と重複キーの2件に加え、コミット `9dee379` からの隔離worktreeで4件を個別に変更した。Aの資格をBへ照合する比較を外すとBへの拒否試験が失敗した。Hub側の期限を外すと応答を保持した期限超過試験が失敗した。所有者の受付終了を見ないようにすると、内部終了中にrunningを返し拒否試験が失敗した。CLIの応答先の照合を外すと、別runを認めて試験が失敗した。いずれも所定のアサーションと終了コード101、変更前のSHA-256へ完全復元を確認した。[機械記録](negative-proof.json)

## 失敗の証跡

独立 release R1 は既存の拡張ワーカーの強制取消試験で一件失敗した。Sodaのペイン内スモークを実行する前に停止したため、初回の外部検証を合格としない。[生出力](external-pane-invocation-r1.log)

```text
---- runtime::extensions::tests::extension_owner_failure_still_finishes_auth_and_releases_server_lease stdout ----
thread 'runtime::extensions::tests::extension_owner_failure_still_finishes_auth_and_releases_server_lease' (822690) panicked at crates/server/src/runtime/extensions.rs:689:9:
assertion `left == right` failed
  left: Ok(StopReport { complete: true })
 right: Err(ShutdownIncomplete)
test result: FAILED. 610 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 114.90s
error: test failed, to rerun pass `-p sodashitsu-server --lib`
smoke: fail (exit 101)
```

T5で中止要求と中止完了を区別し、後者を確認してから通常停止を開始するよう試験を修正した。変更後の同じ試験をdebugで単独実行して成功。終了未完了の結果、Auth 停止、実 state lease の回収を同じ試験で引き続き確認する。

## 起動確認

コミット `5302fed` を別の作業ツリーへチェックアウトし、独立したビルド先・専用HOMEで `aidev smoke 20261118-native-pane-invocation` を実行した。Rust 706件（共通プロトコル17、CLI55、サーバー634）と実起動2本が失敗0で成功した。debugで重複して実行した件数は合算しない。恒久スモーク35本の設定をバイト単位で復元し、外部ツリーの追跡対象に差分がないことを確認した。[生出力](external-pane-invocation.log) [検証情報](external-pane-invocation.json)

```text
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
smoke: pass (exit 0)
```
