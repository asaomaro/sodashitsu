# 検証 · 現在のエージェント会話の書き出し

## T1

通常WSで使う起動引数のUUID、未知項目（パス指定）の拒否と、開始メタデータの件数・ファイル長・SHA-256を確認した。全32メモの名前・長さが入った開始応答に本文はなく、8KiBの出力枠に収まる。64KiBの片はpadding付き標準base64で87,384バイトになる。末尾の一バイト、終端の空片、範囲外を同じワイヤ契約で確認した。

```text
$ CARGO_INCREMENTAL=0 cargo test --offline --locked -p sodashitsu-protocol --features json
test result: ok. 65 passed; 0 failed
test result: ok. 5 passed; 0 failed
test result: ok. 9 passed; 0 failed
```
