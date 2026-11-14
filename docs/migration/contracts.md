# 通信契約の準備台帳

正典は [inventory.json](../../fixtures/contracts/inventory.json)、出所は[manifest.json](../../fixtures/contracts/manifest.json)、生成概要は[README](../../fixtures/contracts/README.md)。
WSのMETHOD_SCHEMASから全キーと定義位置を採取し、合成paramsを原典schemaで検証した。`captured`はparams validationの取得だけを表す。serviceのresponse/error/auth/events、Rust実装の完成や全体互換を表すものではない。不明な列はnull/unmappedで残す。

```sh
node tools/compat/capture.mjs /path/to/reference fixtures/contracts --check
python3 tools/compat/check.py
```

参照HEADは固定し、tracked変更のある参照repoは拒否する。TS型消去先と出力は参照repo外へ置き、main/CLI/serverは実行しない。fixture入力はnull/配列/空object/固定UUID等の合成値だけで、利用者の実state/会話/credentialは使わない。

台帳にはHTTPのpath literalとprefix/static入口、sodactlのUSAGE_LINES、sodaのParsedArgs command variant、保存に関係する可能性のあるstatic filename、docs全ページを含む。これらはすべて`unmapped`で、HTTP methodや認証、動的path、委譲されたsubcommand、保存schema/所有者の完全な対応付けは未実施。filenameには外部agentの記録やログ文面も含み得る。

`migration-evidence`だけは過去に独立review済みのframe/line/process/launch/flowの限定検証を`verified`として指す。fixtureとtest-resultのhashを検査し、既知の5証跡以外を同じ扱いにしない。これをWS handler全体の完了へ読み替えない。
