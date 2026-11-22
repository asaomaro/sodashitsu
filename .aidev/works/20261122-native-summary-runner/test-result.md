# 検証結果 · Claude CodeとCodexの専用会話要約

## 初回の固定候補

`7c54b03f` の隔離したworktreeでスモーク3コマンドが成功した。プロトコル1件、ランナー17件、会話読取り79件、キャッシュ22件、会話WS10件の計129試験を実行した。通常の機器選択から実OpenSSHでAとBを接続し、選択したBの会話だけを生成とキャッシュで取得した。

## 起動確認

固定候補 `24261bf0` を本作業フォルダの外のクリーンなworktreeで使用した。Rustのリリース試験はプロトコル1件、ランナー18件、会話読取り79件、キャッシュ23件、会話WS10件で計131実行。ローカルの関連試験44件も成功した。

- AC1。両CLIの実フィクスチャを管理WSで呼び、初回、同じ読み取りの再利用、除外追記、差分入力、明示的な再作成を比較した。起動回数、argvとstdin、本文の更新、キャッシュを照合した。通常の機器選択と実OpenSSHから選択したBだけを要約し、本文が同じB経路に保存された。
- AC2。両CLIの再起動後の再開、既発行IDの新規実行への転用、現在のペインと同じIDの拒否、退役後に再発行されたIDを検証した。元のキャッシュを送信前に保留して退役・再発行を起こすと、そのキャッシュには本文と同じ時刻に加えて `session_id: null` が返った。
- AC3。実子孫の停止と回収、回収保留中の枠保持、stdout上限、非ゼロ終了の診断漏れ、長い応答の物理送信中の失効を検証した。実管理WSで要約待ちだけがアイドル期限を超えて継続し、別のアイドルWSは閉鎖した。

固定候補のログは `/tmp/soda-native-summary-fixed-24261bf0.log`。

```text
ok isolated OpenSSH: A and B records, stale scope closed before body, fresh B context
ok OpenSSH summary: generated and cached only the selected B conversation
ok isolated OpenSSH: A and B records, stale scope closed before body, fresh B context
smoke: pass (exit 0, 3 本)
```

別の実配布試験では、同じ管理WSで受信がない61.57秒をまたいで要約結果を受け取り、その直後のpingにも応答した（`/tmp/soda-native-summary-real-idle-fixed.log`）。

```text
summary completes and same management WS answers ping after 61.57s without inbound traffic
```

## 失敗の証跡

前候補の配布バイナリで、実管理WSへ要約要求を送った後に無通信とし、フィクスチャの実プロセスを61.5秒で解放する試行を行った。受信の60秒で閉鎖した（`/tmp/soda-native-summary-real-idle-negative.log`）。

```text
AssertionError: expected summary JSON, got opcode 8 after 60.01s
```

## 未検証の穴

Linuxの実子プロセスと制御済みCLIフィクスチャを使用した。実サービスへのリクエスト、Vue/TUIの導線とLinux以外の実機検証は別途必要。
