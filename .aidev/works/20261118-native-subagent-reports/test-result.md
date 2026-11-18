# 検証記録

## T1 型と状態

共通RustプロトコルはJSONを有効にして24件、無効にして5件が通過した。親会話無し・異なる親・Codex、開始前の停止と報告済み0件、同じ親の再開・親替え・親の終了、重複、256件からの枠再利用、64件への表示制限と件数の不完全な印、最大長の子報告を確認。RustサーバーとCLIのビルド検査も通過した。現行runへの子の受理はT2で接続する。

別worktree・別ビルド先で親の照合と件数が不完全な印をそれぞれ外し、該当の試験が失敗すること、元のSHA-256への復元を確認した。[検証情報](t1-negative-proof.json) [親会話](t1-negative-parent-identity.log) [件数](t1-negative-count-incomplete.log)

## T2 Hub・HTTP

Rustサーバーの関連14試験が通過した。実Unixと通常ログインの現在run、別親、別ペイン、停止と再作成、削除、24KiB以下の最大符号化と先頭64件、共通4枠と429、実HTTPで受付後に期限を迎えた場合とログアウト、期限後も生きている応答先、親と担当観測の応答形を確認した。ブリッジで成立した実資格を使い、Hubでも親・子の読み取りを両方拒否する別試験1件が通過した。

## T3 実CLI

sodactlの全62試験が通過した。5本の実フック試験で、公式形の開始と終了、コロンとUTF-8の種類、本文・パスの除外、終了の128KiBと上限の1バイト超過、開始・親・Codexの32KiB、正規の子イベントに対するCodex拒否、UID・応答・無出力と単一締切の既存試験を確認した。

## T4 設定と起動

デバッグ版の実Rustと二つの実PTY、実sodactlを使い、親子のライフサイクル、同じ親の再開からの保持、別親への切替と古い終了、別ペインの資格流用、同じ状態ディレクトリで再起動した直後と新runを確認。実stdioブリッジもサブエージェントのローカル専用ルートを拒否した。シェルとPythonの構文検査も通過した。

## 負対照

T1に加え、隔離worktreeと独立ビルド先で、受信側が生きている間の期限判定、Claude開始の32KiB上限、Hub内部の実ブリッジ資格拒否を別々に外した。対応する試験は狙った判定で失敗し、変更箇所を元のSHA-256に戻して外部ツリーがクリーンであることを確認した。[検証情報](runtime-negative-proof.json) [Hubの期限](runtime-negative-overdue-live-receiver.log) [CLIの上限](runtime-negative-large-claude-start.log) [ブリッジ資格](runtime-negative-bridge-principal.log)

## 受け入れ照合

| 基準 | 検証内容 |
| --- | --- |
| AC1 | 公式形式を二つの実PTYから実CLIに入力。通常HTTPで子ID・種類、開始前の未報告、終了後の0件と無出力を照合。 |
| AC2 | 別親と別ペイン、旧run、Codex、未ログインと入場後のログアウト、実ブリッジのHTTPと内部資格、応答から親IDや本文を除くことを照合。 |
| AC3 | 同じrunで同じ会話を再開すると保持、別会話・終了では初期化。別会話の遅い停止、削除、スコープと通常再起動を検証。 |
| AC4 | 最大256件・表示64件、重複と再利用、一覧省略と件数不明、HTTP実符号化24KiB、入力32/128KiB、読取とローカル枠・期限・回収、別PTYの疎通を検証。 |
| AC5 | 設定例と報告の範囲を文書化。既存の親報告、担当観測、状態照会、通常HTTP・PTYを確認。 |
| AC6 | 実起動2本、5件の負対照、隔離環境で配布バイナリを検証し、独立した横断点検と最終レビューを用いる。 |

別OS、実サービスのClaude Code設定に入れた状態でのフック発火、説明や入れ子の情報、グラフと画面への表示は未検証です。

## 起動確認

コミット `a723fc0` の配布用ビルドを外部worktree、独立ビルド先と専用HOMEで `aidev smoke 20261118-native-subagent-reports` に通した。Rust727件（protocol24、CLI62、server641）、実起動2本、失敗0。外部ツリーの追跡ファイルに変更がなく、configの37入口をバイト単位で復元した。利用手順のClaude Code/Codex双方の設定例もJSONとして検証した。Claude Codeの `command` と `args` の組み合わせ、および子の停止イベントの入力項目を公式資料で照合した。[コマンドフック](https://code.claude.com/docs/en/hooks#command-hook-fields) [SubagentStop](https://code.claude.com/docs/en/hooks#subagentstop)[生出力](external-subagent-reports.log) [検証情報](external-subagent-reports.json)

```text
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native agent report smoke passed: two real panes, official Claude and Codex input, local HTTP, cross-pane denial and normal restart
native subagent report smoke passed: official child hook input in real PTYs, local counts and parent scope, cross-pane and stale-run denial, restart
{"scope": "actual native server/stdio CLI/Unix kernel peer/current auth/HTTP/PTY; SSH and A proxy pending", "server_processes": 2, "positive_bridge_processes": 3, "rejection_processes": 7, "binary_stdout_only": true, "private_home_cwd_path": true, "long_unicode_inert_state_path": true, "remote_eof_with_stdin_open": true, "bridge_at_most_two_threads": true, "bridge_disconnect_preserves_pty_run": true, "restart_preserves_entity_uuids": true, "new_boot_rejects_old_realm": true, "terminal_client_pane_invocation_denied": true, "terminal_client_agent_report_routes_denied": true, "terminal_client_subagent_reports_denied": true}
smoke: pass (exit 0)
```

## 最終レビュー指摘の再実装

明示停止を受理すると、そのrunの親報告と子一覧をその場で解放する。停止完了の後、状態照会や再起動を挟まずに保持値を直接確認した。トポロジーと報告の12試験がすべて通過した。修正前の実行は、同じ保持値の検査で失敗した。外部ツリーの追跡状態を復元した。[負対照の生出力](runtime-negative-explicit-stop.log) [検証情報](runtime-negative-explicit-stop.json)

## 修正後の起動確認

コミット `f1c9c4c` の配布用ビルドで隔離環境を再検証し、停止の回帰試験を含むRust728件（protocol24、CLI62、server642）と実起動2本が通過した。config37入口のバイト単位での復元と外部ツリーのクリーン状態を再確認した。負対照は最終的に6件。総合判定730件合格、失敗0。[生出力](external-subagent-reports-r2.log) [検証情報](external-subagent-reports-r2.json)

```text
native subagent report smoke passed: official child hook input in real PTYs, local counts and parent scope, cross-pane and stale-run denial, restart
smoke: pass (exit 0)
```
