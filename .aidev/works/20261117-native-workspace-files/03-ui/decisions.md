# 決定記録

## D1: 受入済みcurrent file APIへVueを直接結ぶ
- 背景: 02-runtimeは実認証/Source/journal/HTTP/owned IOと外部committed smoke/fresh finalを受理済み。
- 決定: 親の凍結scopeどおり、5taskでstrict transport/readonly owner/document-save owner/native modal/actual DOM検証を直列実装する。rootが実装し独立contextは点検だけ。
- 理由 / 代替案: 初回移行/Node API alias/新しいPJ設定保存やGUI grantを作らず、actual current値と既存AppManagerを使う。単層子なので再splitしない。
- 影響: 重要T1〜T4をtaskcheck、T5がdoc/test-onlyならcrossに集約。JS拡張Node/Python音声/上位残機能の扱いは変更しない。ユーザー確認不要のautonomous方針を継承する。

## D2: 標準JSON grammarを共有し、fileごとの上限と不確定保存を明示する
- 背景: 既存appJSONは標準grammar/decoded duplicate keys/有限depth-node-byteを検査し、Client.httpはbounded stream/fatal UTF8/取消を所有する。
- 決定: fileJSONは既存のpure appJSONへsmall3/64・large6/20000を明示して委譲し、新しい同機能parserを複製しない。既存app既定は変更しない。HTTPのfinite error decoderはfile観測でのみ指定し、他のendpointの既定処理を維持する。
- 理由 / 代替案: API間のgrammar差や無制限error読込を避ける。saveの5xx/失われた応答/不正成功DTOはeffectを断定できないのでoutcome_unknownにし、既知文書IDのstatusへ委ねる。read replyはWebCryptoのSHA256で実bytesとversionを検査し、その非同期完了後もconnection世代を確認する。
- 影響: 新Files codec/Client6methodsとscoped testsだけをT1に追加。公開APIのGUI grantは作らずsession-only。未接続UIなのでbundle/served DOMの受入はT4/T5へ残す。scope/document ownerはT2/T3で実装する。

## D3: 各native publicationを観測し、実readonly jobは一つだけ所有する
- 背景: Vue watchのbatchだけでPJ文字列を比べると、同一batch中のA→B→Aを見落とす。取消を送った直後に新IOを無制限に起こすと、取消未完了のrequestが積み重なる。
- 決定: FileClient.observeを各native state publicationへ接続する契約を作り、PJ/選択/可視性/接続世代のlocal generationを進める。T4でAppのstate hookから呼び、Vue watchだけに依存しない。owned promiseは一つ、待ちintentは最新一つで置換し、旧promiseの実settlement後にだけ次を開始する。
- 理由 / 代替案: 一般focusや他PJの変更ではscopeを捨てず、PJのABAは必ず記録する。read cancelは表示採用を直ちに止めるがdisposeも実promiseを回収するまで待つ。idle pollingや大きな履歴cacheを持たない。
- 影響: source hook/dirty draftとの実結線はT4、document leaseはT3でgenerationへ固定する。readonly ownerはdraftを破棄したりDOM focusを動かさない。Scope再取得はview変更か明示refresh/操作だけ、失敗時の自動再試行は無し。
