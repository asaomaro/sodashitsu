# 検証 · 会話の引き継ぎCLI

## T1 応答の検証

`cargo test --offline --locked -p sodashitsu-protocol --features json` はライブラリー73件、フレーム5件、 JSON 9件が成功。実際のサーバーの出力から作ったfixtureで、元の会話・ペイン・種類の違い、受領名とUUID、片の64KiBと終端、base64、位置、現行の登録結果と固定argvを確認した。
