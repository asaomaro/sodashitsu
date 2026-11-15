# native JSON値

`protocol::json`は標準UTF8と`serde_json::Value`を使う有界parser/encoderです。旧RawJson/UTF16/ECMAScript処理へ委譲するadapterを含みません。request/reply/controllerは[native RPC](extensions-rpc.md)へ切替済みです。旧ECMAScript正規化のjson_values module・feature・ryu-js依存・専用oracleは撤去済みです。config/approvalもnative登録/承認へ直接切替済みで、raw_jsonのexport/featureと未使用sourceも削除しました。無効化状態も[native state](extensions-state.md)へ切替済みです。

```rust
use sodashitsu_protocol::json::{parse, encode, Limits};
let limits = Limits::default();
let value = parse(br#"{"id":9007199254740993,"text":"hello"}"#, limits)?;
assert_eq!(value["id"].as_u64(), Some(9_007_199_254_740_993));
let text = encode(&value, limits)?;
assert_eq!(parse(text.as_bytes(), limits)?, value);
# Ok::<(), sodashitsu_protocol::json::Error>(())
```

入口はjson featureで提供します。i64/u64の範囲の整数は整数として保持し、f64は標準serdeのfloat_roundtripで正確に保存・再読込します。範囲外の整数表記もserdeの通常Number処理に従い、任意精度整数は追加しません。すべての数値をJSのbinary64へ丸めたり、非有限数をnullへ直したりしません。

不正UTF8/JSON/孤立surrogate/非有限数を拒否し、BOMを除去しません。文字列中のBOMは普通の文字として保持します。objectの重複keyはUnicode escapeを解釈した後で拒否します。通常の`__proto__`等のkeyは削除しません。JSON出力のescapeや順序は標準serializerに従います。

| 制限 | default | 硬い上限 |
|---|---:|---:|
| input bytes | 4MiB | 4MiB |
| output bytes | 8MiB | 8MiB |
| Value depth | 48 | 64 |
| Value nodes | 65536 | 65536 |

すべて1以上の値を指定します。rootはdepth1・node1で、array/objectの子Valueへ進むたびdepthとnodeを加算します。key自体はnodeではありませんが、そのbytesと各entryの子Valueは上限対象です。

parserはserdeのDeserializeSeedで各Valueの生成前にdepth/node予算を消費し、巨大treeを作り終えてから判定する方式にしません。入力byte数を最初に制限し、通常のsyntax/UTF8の検査はserdeに任せます。解析途中で上限に達した場合は、残りを解釈せず止まります。

`validate(&Value, Limits)`は構造制限と単独文字列の明白なbyte超過を検査し、使用node数を返します。escapeや句読点を含む完全な出力byte数はencodeで検査します。複数paneの合計node予算をclone前に検査するために利用します。

encoderも既存Valueのdepth/nodeを検証し、出力byte上限は有界writerで追加前に確認します。成功した場合だけ完成Stringを返し、部分出力は公開しません。エラーはInvalidLimits / InvalidJson / DuplicateKey / InputLimit / OutputLimit / DepthLimit / NodeLimit / Allocationの固定分類で、内容やkeyを含めません。Allocationは出力writerのtry_reserve失敗を表し、通常のparser割当失敗からの回復を保証するものではありません。

```sh
./scripts/smoke --json
```

production json featureだけで通常のValue・UTF8・整数/f64・roundtripと重複/node/出力上限の拒否を確認します。実state・ファイル・ネットワーク・プロセスを使いません。JSON成功はメソッド別のschemaや操作の認可を意味しません。旧raw_jsonファイルは削除済みです。端末のnative切替と未使用旧tools/fixtureの撤去も実施済みです。製品サービスの結線・他OS・正式性能は後続です。
