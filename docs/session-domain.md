# 保存セッションのdomain境界

`sodashitsu-domain`はschema1のsession.jsonを検証・正規化する純粋libraryです。ファイルI/O、復元・shell起動、状態変更・認証は後続serverの責務です。

```rust
use sodashitsu_domain::SessionDocument;
let document = SessionDocument::parse(
    br#"{"schema":1,"savedAt":"","workspaces":[],"focus":null}"#
)?;
assert_eq!(document.as_value()["groups"], serde_json::json!([]));
# Ok::<(), sodashitsu_domain::Error>(())
```

`as_value()`は不変参照、`into_value()`は所有値、`to_json()`は正規化済みJSON bytesを返します。未検証Valueからのconstruct、可変参照、Deserializeは公開しません。ErrorはInvalidJson / LimitExceeded / InvalidSessionの固定分類で、入力内容や秘密を含みません。schema成功は起動や操作の認可ではありません。

通常の保存IDは文字列を保持します。UUIDへの置換や再採番はしません。新規entityのID発行は今回のAPIに含みません。schema番号は1、groups欠落は空配列、未知keyは通常除去します。壊れた任意のsidebar layout/repoGroupsだけを捨て、必須値やstrict assistant所有情報の不正は文書全体を拒否します。旧tabの緩い参照検査と、views/display anchorがあるtabの厳しい整合検査を区別します。assistantのdevice UUIDは小文字へ変換し、full UUIDからのbase36名との一致を確認します。通常versioned UUIDのhexは大文字も受理、特殊なmax UUIDは原典同様小文字限定です。

文字列のmin/maxは参照元Zod4.6.5と同じUnicodeコードポイント数です。JSON数値はbinary64へ正規化し、十進読取りはserde_jsonのfloat_roundtripを使います。重複JSON keyは最後の値を使います。

入力上限は4MiB、JSON object/arrayの入れ子48、parse後全ノード131072です。未知key内も予算対象にします。原典にはこの固定予算が無いため、超過は明示的な互換差として拒否します。さらに、JSON.parseが許容するescaped lone surrogateと未知fieldの非有限数値（例1e400）はInvalidJsonで拒否します。置換・欠損させて保存しません。これら2件のsource受理結果をoracleのdifferencesへ保持しています。既存の全保存を復元できるという製品全体の受入は未完了です。

`tools/compat/session/capture.mjs`は固定参照HEADの7sourceから対象宣言だけAST抽出し、server/保存I/OをimportせずZodで実行します。出力は参照フォルダの外だけです。329case（97受理232拒否）で受理・正規化・roundtripを比較し、2件のJSON境界差も明示検査しています。出所のhashはoracleとworkのsource-audit.jsonにあります。

```sh
./scripts/smoke --session
```

release exampleは明示指定された比較fixtureだけを読みます。実利用state、稼働中server、PTYには触れません。
