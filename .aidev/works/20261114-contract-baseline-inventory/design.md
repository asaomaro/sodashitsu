# 仕様: 契約・機能・性能基準入力

## 概要 / 設計方針
sourceを固定して自動抽出できる事実をledgerへ集約し、不明な意味はnull/unmappedで保持する。285methodの移植完了ではなく、追跡対象とvalidation goldenの準備を完了させる。

## 対象範囲
tools/compat/capture.mjs、fixtures/contracts/{manifest.json,inventory.json,rpc-params.ndjson}、docs/migration/contracts.md。tools/perfの条件/manifest validatorとANSI corpus generator、fixtures/perf、docs/migration/performance.md。正典はJSON、Markdownは概要。

## 依拠する既存の事実
research F1–F6/A1–A4。method/spreadはprotocol/messages.ts METHOD_SCHEMAS、CLI一覧はcli/cliArgs.ts USAGE_LINES、HTTP handleとArtifactFiles ARTIFACT_PREFIX、保存はSessionFile.ts SessionFileDataSchema/FsSessionFile。予備/正式条件の出所は全体design「性能予算/比較方法」と全体work evidence/baseline-summary.json。出所の全実hashは新manifestで保持する。

## データ / API
- capture.mjs REFERENCE_ROOT OUTPUT_ROOT [--check]。rootは明示入力、HEAD/全読込file SHAをmanifestへ保持。出力はtemp stagingで完成させ、checkならbyte一致を判定する。sourceは一切変更しない。
- protocol全非test TSをtempへtranspile、node_modulesは原本protocolのものへsymlink。importはmessages.jsだけ。75module/285keysは今回のsnapshot値で、実数とkey集合を動的検証する。ASTでobject literal/spread/importを辿りsource/lineを対応、解けない形式はhard error。
- rpc-params.ndjsonは1case/行。4synthetic inputs（null、[]、{}、固定UUIDを持つobject）×全method。各行はschemaVersion:1/sourceCommit/sourceFileSha256/oracleRuntime/caseId/request/expected/normalization/limitations。expectedはsafeParse success/dataまたはissues（code/path/messageのみ）。runtime例外はcaseをblockedとして明示し欠落させない。
- ledger rowはid/transport/method_or_path/source/request_fixture/response_fixture/error_fixtures/events/auth_scope/owner/os/stage/statusを必須保持。unknownはnull、未取得collectionは[]、statusはunmapped/captured/implemented/verified/blocked。WSはparams validationだけcaptured、他意味のcoverageはunmappedと明記。

## 抽出規則 / 振る舞い
1. WS keyのAST集合とruntime集合を完全一致検査。schema出所はkey定義objectのsource anchor、transitive source hashもmanifestへ。
2. HTTP handleの既知入口をsource anchorとともに記録し、WS upgrade/別helper serviceは別のunmapped入口を明示する。HTTP成功/認証は推測しない。
3. CLIはUSAGE_LINESをASTのstring arrayから取り出し、sodaはUSAGE文字列とParsedArgs command型/parseArgsを入口として保持。help一覧の取得と実コマンドのJSON/exit互換を混同しない。
4. server非test TSの保存file literal（json/jsonl/lock/key/pem/sock等）を候補として収集。動的path/DB等は自動網羅できずlimitsへ明記。文書はAGENTSから参照されたdocsとdocs内全ページを入口として列挙し、feature実装を断定しない。
5. 既存frame/line/launch/flow fixtureとprocess smokeの証跡をseparate evidence rowへ対応付ける。該当検証範囲だけverifiedとして記載しhost/製品全体へ拡張しない。
6. 性能条件JSONはpane1/9/32、132x43、scrollback5000、idle60/180×3、1MiB ANSI/64KiB/s、startup/latency30、30分安定性を固定。corpusは決定的生成でUTF8を途中切断せずASCII padして1MiB。hashを記録。manifest validatorは条件/対象group/単位/失敗・noise・raw samplesを確認し、資料だけでpassを返さない。採取command/手順は隔離stateと旧新交互実行、drain完了を必須とする。

## エラー / 安全
参照root/HEAD/hashは固定照合。main/CLI/serverをimportしない。原本を実行するのはprotocol schema moduleのみ。出力は合成値限定、実state/credential/UI conversationは取得しない。途中失敗で既存goldenを壊さない。決定性に時刻/一時pathを入れない。環境依存runtime metadataは明示してfixture条件にする。

## 受け入れ基準対応 / 入力出所
- AC1: 入力はA1のMETHOD_SCHEMAS原典と固定synthetic4inputs。285key/全case数、source hash/required fieldsをvalidatorで照合し再生成一致を確認する。
- AC2: 入力はA2/A3原文のliteral/usage/docs。必要列・source anchor・null/statusを検証し、検出不能範囲をmanifest/docsへ残す。
- AC3: 入力はA4の既存証跡と全体design条件。fixtureの参照hashを検証し、ANSI corpusと条件manifest/toolの一致を検証。予備値とformal未実施を明示する。
- AC4: 入力は生成物2回の一致、schema/参照validator、性能manifestの誤条件拒否テスト、workspaceチェック/外部smoke/独立review。全体T1の準備受入だけを同期し、各service ACは未完了を維持する。

## 複雑度 / architecture
生成/検証toolとデータのみで製品owner/実行serviceを増やさない。新architecture工程は省略する。taskごとのpoint-in-time commit、最後のreview修正は追加commitで履歴を保つ。
