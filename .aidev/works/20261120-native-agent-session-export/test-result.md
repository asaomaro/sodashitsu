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
