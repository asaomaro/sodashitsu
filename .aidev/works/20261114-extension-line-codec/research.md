# 調査: NDJSON LineReader

## 調査の問い

Q1: 分割/CRLF/超過時の観測をどう維持するか。Q2: どこまでがcodecの責任か。

## 判明した事実

- F1: 既定上限4MiB。改行のないtailが超過すると即too_longを1回queueし、次のLFまで捨てる。
  完成行は末尾CRを1つ除去後に長さ検査するため、分割の仕方でCRの境界挙動が異なる。
  根拠: 現行root packages/server/src/extensions/lineReader.ts LineReader.push/addTail/next、packages/protocol/src/extension.ts EXTENSION_LINE_MAX_BYTES。
- F2: blankはspace/tab/CR/LFのみ。不正UTF8はbad_utf8、BOMはTextDecoder fatal=trueでも先頭1つを除去する。
  BOMだけの行はblank判定後にtext空文字のlineとなり、bytesにはBOMも数える。
  根拠: 同ソース isBlank/next、fixtures/extension-lines.jsonのbom-and-invalid/utf8ケース。
- F3: pushは完成した行のsegmentを保持し、nextで取り出す。heldBytesは未消費bytesであり実割当量ではない。
  segmentの数/完成入力全体のqueueはこのclassだけでは制限しない。EOFをflushするAPIはない。
  根拠: 同ソース heldBytes/push/next。
- F4: 主担当がsourceを直接実行して148ケース/2199stepを採取した。固定seed分割、超過復帰、先にpushを重ねる場合、既定4MiB境界も含む。
  根拠: capture-oracle.mjs、source-manifest.json、fixtures/extension-lines.json。現行rootはmanifest参照、原典照合は委譲していない。

## 影響範囲

Rustの新規extension-host crateのlines module、診断CLIのline-inspect、tests/fixtures/smoke。
JSONの解析やprocess/流量/承認は後続work。

## 実現性 / リスク

VecDequeのsegmentとtailで観測順序を再現できる。Rustはtailを連続Vecで持ち、100個以上の断片でもfragment listを増やさない。
未完成tailの上限だけではhostの全体逆圧にならないため、全キュー有界化は後続workで検証する。

## 実装アンカー

- A1: manifest.root/packages/server/src/extensions/lineReader.ts:25 LineReader、:46 heldBytes、:53 push、:80 addTail、:94 next。
- A2: crates/sodactl/src/main.rs input/run（既存frame-inspectの共有file/hex/16MiB制限）。
- A3: crates/extension-host/src/lines.rs（新規）。fixtures/extension-lines.jsonがgolden。

## 実装時の注意

完成行の長さはCR除去後。超過tailのbytesは検知したpush全体の累積長。
UTF8はstrictで、binary frameのlossy decoderを流用しない。EOFで未完成tailを勝手にlineにしない。

## design への申し送り

CLIのline-inspectはJSONメソッドではなくframingを検査する。TooLong/BadUtf8もJSONイベントとして正常に報告し、hex/IO/引数の失敗と分ける。
GUI部品はないためUI規範の追加照合は対象なし。
