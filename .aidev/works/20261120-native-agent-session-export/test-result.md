# 検証 · 現在のエージェント会話の書き出し

## T1

通常WSで使う起動引数のUUID、未知項目（パス指定）の拒否と、開始メタデータの件数・ファイル長・SHA-256を確認した。全32メモの名前・長さが入った開始応答に本文はなく、8KiBの出力枠に収まる。64KiBの片はpadding付き標準base64で87,384バイトになる。末尾の一バイト、終端の空片、範囲外を同じワイヤ契約で確認した。

```text
$ CARGO_INCREMENTAL=0 cargo test --offline --locked -p sodashitsu-protocol --features json
test result: ok. 65 passed; 0 failed
test result: ok. 5 passed; 0 failed
test result: ok. 9 passed; 0 failed
```

## T2

Claudeの「task」と「keep tests focused」、Codexの「remote task」を実エンジンのファイル名と形式の治具に置いて確認した。選択済みの会話と物理ファイルを既存の現会話表示と同じ方式で探し、完結した原文と独立SHA-256が一致した。Codexのグローバルメモ、リンク、予約名、重複、読めないメモは結果から除かれた。32メモと512KiBの境界、32MiBちょうどの記録と1バイト超、文字コード・JSONLとIDの異常、書き出し途中の同名差し替えを検証した。

固定版の末尾空白の試験を以前のコードに適用すると `Io(InvalidData)` で失敗した。修正後は最終オブジェクトの末尾のU+00A0などを検証時だけ外し、コピー中の原文とダイジェストは一致した。64KiBの境界をまたぐUTF-8文字は両側の窓から連結して書き出し、後続の複数窓にわたる未完行は含めなかった。

```text
before: test result: FAILED. 0 passed; 1 failed
$ CARGO_INCREMENTAL=0 cargo test --offline --locked -p sodashitsu-agent-usage --features test-support
test result: ok. 39 passed; 0 failed
```

## T3

匿名FDを通じて読み戻し、接続IDを取り違えると登録と公開を拒否した。別接続が開始した書き出しは同じ認証でも片を取得できない。確定済み・実作業中を合わせて4件のときは次の開始を拒否し、既存の転送の片は取得できる。切断と通常の期限で結果の受付を止めても、保持中の実I/Oが終了するまでは枠を使う。片の4秒が先の例はタイムアウト、転送の期限が先の例は対象無しを返した。

Bの検証は実WSを別ソケットに維持し、物理Peerだけを停止した。既存の待機転送が枠を返す間も、取り消された実I/Oを止めたままの枠は保持された。作業を解放して4枠すべてが戻り、BのWSリースは生きていた。開始10秒を越えた場合に索引へ登録しないことと、5分の期限による待機分の自動回収も確認した。

最初に試した一時FD作成のライブラリーはLinux側のモード既定が私有条件を満たさず、試験で拒否された。次の候補は実親FDから直接 `O_TMPFILE | O_EXCL` を使い、名前を作らず0600で開く。ファイルシステムから対応外の応答が返る場合は書き出しを拒否する。

```text
$ CARGO_INCREMENTAL=0 cargo test --offline --locked -p sodashitsu-server --lib transfer_
test result: ok. 6 passed; 0 failed
```

## T4

実WebSocketから開始し、作業中のping、同一接続での一件枠、同じログインの別接続の拒否、複数片とメモ、元ファイル差し替え後の復元、末尾の空の完了を観測した。開始の同期受付前に報告を変えた場合は登録されない。通常ログインを失効させた場合は、他のログインの転送を保持した。

Bでは、物理Peerだけを失効させた場合の受付拒否と、物理Peer・セッションは有効でWSリースだけを失効させた場合の書込み停止を別に試した。後者では、旧実装のClose送信がキュー済みの開始結果を送信することを実WSフレームで再現した。修正後はCloseによる再書込みを行わず、開始メタデータ・データ片のどちらも失効したリースに送らなかった。Aの中継ではBの片が準備された後の選択失効で旧本文を止め、新しい選択で旧IDを拒否した。

```text
before: queued work_export_start body reached its revoked B socket
before: left: Number(2), right: 2
before: FAILED. 0 passed; 1 failed
$ CARGO_INCREMENTAL=0 cargo test --offline --locked -p sodashitsu-server --lib transfer_
after: test result: ok. 13 passed; 0 failed
```

## T5と全体点検

隔離したAとBを実OpenSSHでつなぎ、同一会話IDの別々のClaude記録、現在のCodex報告に切り替えたBの記録を実WSの片から復元した。それぞれで書込み途中の末尾を含まず、独立SHA-256が一致した。Claudeのメモを名前から取得し、Codexの全体メモは索引にも内容にも現れず、除外を示す警告が返った。旧SSHの通信をチャンク応答が進む直前に閉じて本文を止め、選び直したBで旧IDを拒否し、新規IDでBの本来の本文を返した。

```text
ok isolated OpenSSH: A/B Claude and B Codex snapshots, complete bytes and SHA-256, stale chunk and old ID rejected
```

## 物理アタッチの負対照

BのWSとセッションを有効にしたまま、実Peerだけを切断した。アタッチの終了通知を待つ処理と、開始結果を登録する最後の物理アタッチ確認だけを外した版では、受付試験が期待する `authentication_required` が欠落し、別の試験は実I/Oの取消が届かずタイムアウトした。キュー済み応答を閉鎖処理で流さない別のWSリース試験は、両処理を外した場合も通過した。二箇所の確認を戻し、ファイルが候補のコミットと一致することを確認した。

```text
physical acceptance: left: Null, right: {"code": "authentication_required"}
physical I/O cancellation: Elapsed(())
test result: FAILED. 1 passed; 2 failed
```

## 配布用のコミットから別作業ツリーで検証

配布候補 `c6c40a2a` を外部作業ツリーへ完全なコミットIDで展開し、利用状況と会話記録39件、永続部品74件、プロトコル79件、サーバーライブラリー953件、runtime結合7件が通過した。標準テストの既存除外は9件。releaseのA/B実OpenSSH、fmt、外部の追跡ソースに差分が無いことを確認した。

Codexの実通信を追加した `9dfe581f` に展開し直し、外部のreleaseでA/B ClaudeとB Codexを復元した。前の候補から製品コードの変更はなく、同じバイナリー契約を再利用した。両候補でsmokeが通過し、外部の追跡ソースは変更されなかった。

```text
c6c40a2a: test result: ok. 953 passed; 0 failed; 9 ignored
c6c40a2a: test result: ok. 7 passed; 0 failed
c6c40a2a: smoke: pass (exit 0, 5 本)
9dfe581f: ok isolated OpenSSH: A/B Claude and B Codex snapshots, complete bytes and SHA-256, stale chunk and old ID rejected
9dfe581f: smoke: pass (exit 0, 3 本)
```

## 受け入れの確認

| 受入基準 | 結果 | 観測 |
| --- | --- | --- |
| AC1 | PASS | 固定版のClaude・Codexの主会話とメモ、サイズ32MiBと1バイト超、異なる会話ID、完結行、実SHA-256を観測した。 |
| AC2 | PASS | 実WSの複数片を復元し、末尾空片と範囲外、元を差し替えた後の再読取り、個別メモを検証した。 |
| AC3 | PASS | 同一ログインの別WS、期限の優先、確定前の報告変更と失効、送信受付失敗・フラッシュ失敗、実I/Oの回収順と容量を個別に観測した。 |
| AC4 | PASS | AとBを物理OpenSSHでつなぎ、同じ会話IDの別々の本文とダイジェストを照合した。旧応答を止め、新しい接続で旧IDを拒否し、作成し直したスナップショットを復元した。 |

隔離した二台のサーバープロセス・状態ルート・HOMEと、標準のOpenSSHクライアントを使った。正規の `sodactl agent report-hook` を実PTYから呼び出し、試験形式のClaude/Codex記録の実ファイルを読み取った。実アカウント、既存の利用者の状態、後続の受信側登録とVueの表示は今回の対象に含めていない。

## 最終レビューR1の回帰

Codexの最新候補に、サイズ32MiB+1かつ先頭が有効なJSONLでない実ファイルを置き、古い同IDの候補には正しい記録を置いた。以前のコードは先頭を読んで古い候補に進み、上限エラーのアサーションが失敗した。修正後は最新候補の実FDを開いた直後に上限を確認し、先頭を読む前に `TooLarge` を返した。現在の本文と利用状況の既存の探索も同じクレートの試験で確認した。

WSの期限試験では実FDを開いた後で作業を止め、開始の期限を進めた。以前のコードは作業の解放を待って返信し、返信時点で枠が既に4に戻っていた（試験の期待は3）。修正後は停止した作業が枠を持ったまま `transfer_timeout` が届き、同じWSで別の書き出しを開始できる。読み取り中に4秒の要求期限だけが先ならタイムアウト、5分の転送期限が先なら対象無しが、いずれも実I/Oを解放する前に返る。実I/Oの容量・FDは実作業の終了まで保持された。

```text
Codex before: FAILED. 0 passed; 1 failed
WS before: assertion left 4, right 3, FAILED. 0 passed; 1 failed
agent usage: test result: ok. 40 passed; 0 failed
server transfer: test result: ok. 14 passed; 0 failed
```

修正候補 `1b1dd35e` を別作業ツリーへ展開し、releaseで記録・利用状況40件、転送と接続13件と期限の実WS1件を確認した。通常A・選択中Bの同IDのClaude記録、BのCodex、独立SHA-256、旧SSHの失効を同候補の配布版で再検証した。fmtと外部の追跡ソース無変更を含む5コマンドが通過した。受入基準AC1〜AC4を再確認した。
