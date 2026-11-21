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
