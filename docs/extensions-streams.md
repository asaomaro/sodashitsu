# 拡張の標準入出力とログ

Node.js製・Rust製の拡張は通常のUTF8/NDJSONで通信します。旧NodeのdecoderやUTF16切断は再現しません。JSON要求・設定・実行serviceの結線は別タスクで整理中です。

stdoutはLF終端、CRLFも許可します。空白行を無視し、BOMは文字として保持します。行のJSON解釈は後段です。不正UTF8はBadUtf8で明示し、正常な未完末尾は完成行として扱いません。読み取りのchunk分割で結果は変わりません。

`LineReader::new(max_bytes)`は1〜4MiBをResultで受け付け、Defaultは4MiBです。行の上限を超えたらTooLongを1回出し、次のLFまで捨てて復帰します。その`bytes`は実全長ではなく、少なくとも`max_bytes + 1`という下限です。正常行のbytesは最後のCR/LFを除いた長さです。tailはCRLF用の1byteを含めmax+1以下、完成行は要求時に取り出すため、行ごとの巨大な事前queueを作りません。未消費pushのqueue上限と逆圧はcallerの責務です。

stderrは`LogBuffer`へ最大4096byteずつ渡し、EOFで`finish()`します。標準UTF8の未完prefixだけ最大3byte保留し、不正なbyte列は通常の置換文字で表示します。制御文字と方向制御は`?`へ変え、Unicode文字の途中で切らず、1行4096byte以下に分割します。ちょうど上限で切った直後の改行による重複空行は作らず、通常の空行は保持します。

保持は200行、古い行を捨てた件数をdroppedへ加算します。snapshotはUTF8 Stringで、未完tailを含め最大201行、finish後は最大200行。oversize/finish後のpush拒否は状態を変えず、finishは冪等です。Debugは本文を出しません。controllerの保持はStringの実capacityと配列headerをbyte計上し、全体8MiB／32件とLRUを維持します。

processのstdout/stderr packetはconsumerが保持する間もbyte予算を所有します。行のTooLong通知も4MiB+1以下で、既存stdout予算に収まります。取消・receiver閉鎖・rate待機・子の回収は引き続きprocess層が担当します。

```sh
./scripts/smoke --lines
./scripts/smoke --streams
./target/release/sodactl debug line-inspect --hex efbbbf7b7d0a
```

line smokeは本番CLIでfile/hexのUTF8・CRLF・BOM・invalid・partial・上限超過からの復帰を検証します。stream smokeは本番default featureのmemory内で行とログを検証します。旧比較fixture・実state・稼働serverを使いません。通常のNode/Rust processの実行自体は維持し、隔離した試験用子でも入出力・逆圧・停止を確認しています。正式な製品性能比較は未完了です。
