# 調査: 契約と基準入力

## 問い / 判明した事実
- F1: packages/protocol/src/messages.ts:1497 METHOD_SCHEMASは直接キーとWorkMethods等10spreadを持ち、MethodNameをkeyofから生成する。同:1933のWS要求はid:string/method/params、成功/失敗envelopeは別。METHOD_SCHEMASのvalidationだけでhandlerのauth/response/eventsは分からない。
- F2: rootがprotocolの非test TS75moduleをTypeScript5.9.3で一時directoryへ型消去し、原本protocol/node_modulesをread-only解決に使ってmessages.jsを実行した。285method、全285のsafeParse({})が例外なし。server/main/CLI/拡張は起動していない。prototype script: .aidev/tmp/probe-protocol.mjs（作業用、成果物generatorで置換予定）。
- F3: packages/cli/src/cliArgs.ts:48 USAGE_LINESがsodactl helpとskill同期の共通一覧。server/src/cliArgs.ts USAGEとParsedArgs/parseArgsはsoda側。main.tsをimportすると起動するためCLI一覧はASTのみで取り出す。
- F4: server/src/http/HttpServer.ts:153–170 handleはlogin-settings GET/POST、login/local-login/logout POST、session GET、artifact/ask-view/display-view prefixとstatic fallbackへ分岐する。artifact prefixはhttp/ArtifactFiles.ts:9の/display-artifacts/。WS upgradeやhelper別serviceをこのHTTP表だけで網羅したと扱わない。
- F5: persist/SessionFile.ts:173 schema1、:196 FsSessionFileはsession.jsonとsession-backups。groups default[]、layout/repoGroups不正は部分的に落とす。AuthFile/PrefsStore/ServeRecordFile/PaneHistoryFile等にも独自ファイルがある。文字列literalの抽出は候補発見であり保存先の完全なschema検証ではない。
- F6: 全体work evidence/baseline-summary.jsonは5秒warmup/30秒sample×3、PSS中央値141.49MiB。source/dist同値未検証。全体design「性能予算/比較方法」はformal idle60秒warmup/180秒×3、1/9/32panes、132x43/scrollback5000、load1MiB/64KiB毎秒、startup/latency各30回。予備値をformal比較へ転用できない。

## 実装アンカー / 影響範囲
- A1: protocol/src/messages.ts METHOD_SCHEMASとspread定義元、同src全75module（AST参照解決+隔離transpile）。
- A2: cli/src/cliArgs.ts USAGE_LINES、server/src/cliArgs.ts USAGE/ParsedArgs、server/src/http/HttpServer.ts handle、http/ArtifactFiles.ts ARTIFACT_PREFIX。
- A3: server/src以下の非test TSの永続化file literal、参照repo AGENTS.md/docs/**/*.md。source/line付き候補と文書入口として分類する。
- A4: 全体work evidenceの3baseline/summary/environment/probe-reference-server.mjs、現repo fixturesと完了work test-result/review。

## リスク / 実装時の注意
- ASTのunresolved spreadを黙って捨てず失敗させ、runtime keyとの集合一致を検査する。transpileはmodule textを書き換えず型消去だけ。sandboxや出所の異なるdistの同値検証ではない。
- schemaのsynthetic paramsはnull/array/empty object/固定UUID等だけ。実環境や設定を読んでfixture化しない。追加fieldsやrefine結果も原典safeParseの戻り値を採る。
- persist候補/文書入口はunmapped、params goldenだけcaptured。Rust routing全285methodや全CLIをverifiedにしない。
- formal performanceはW6で新旧交互に測るため、今は条件/manifest/corpusと既存予備値の区別を固定する。

## designへの申し送り
JSON ledgerを正典とし、可読Markdown概要を生成する。nullやlimitationsを保持し、W0準備完了と各service/全体AC未完了を分ける。GUI無し。
