# 設計: native登録model

## 方針 / 根拠
research A1–A6をroot確認済み。恒久的なregistration moduleを旧config/approvalへ委譲せず実装し、新しいregistration feature(json+serde)で公開。既存consumerは後続native承認core/結線workで直接切替し旧moduleを消す。互換adapter/aliasは作らない。新規pure境界の小leafで、複数componentの状態/IO所有は変更しないためarchitecture追加不要。

## current schema
`{"schema_version":1,"extensions":[{"id":"demo","execution":{"kind":"native","program":"/absolute/program","args":[]}}]}`。schema_version整数1/extensions必須、unknown/重複field/entry id重複/孤立surrogate/非有限/BOMを拒否。旧version/command/tabView/onUnresponsive等のaliasなし。拡張最大16件。

Entryはid・execution必須。description:null、enabled:true、allow:[]、main_view:null、views:[]、on_unresponsive:pass、cwd:nullを通常defaultとする。nullを認めるのはOption型のdescription/main_view/cwd、javascript.node、main_view.mobile_display/terminal_display、views[].terminalだけで、欠落/nullはともにNoneとなりcanonical出力はnull。defaultを持つenabled/allow/views/on_unresponsive/args/requires_project/assistant/targetsは欠落時だけdefaultを適用し、明示nullは拒否する。空descriptionは空文字列として保持する。ASCII idは小文字/数字先頭、続き小文字/数字/_/-の1–64文字。descriptionは最大200 Unicode文字/800bytes、表示文字列はNUL/controlを拒否。

Executionはkind internally-tagged enumでnative{program,args}またはjavascript{script,args,node}だけ。program/scriptは現在OSのstd Pathでabsoluteかつ4096bytes以下/制御文字・NULなし。nodeも指定時同条件。argsはdefault[]、最大64件/各8192bytes/合計32768bytes、NULだけ拒否（改行等を通常のargv値として保持、shellへ展開しない）。cwdはuserのみoptional absolute path、projectでは指定を拒否。pathの実在/権限検査や実行は行わない。

Allowはscript-html/agent-start/desktop-agent、重複なし最大3でcanonical時に名称順。on_unresponsiveはpass/block。通常の権限schemaを表すだけで許可・承認ではない。

## 表示機能
A1/A2の通常機能をnative main_view/viewsへ表す。main_viewはtitle/display必須、mobile_display/terminal_display optional、requires_project defaultfalse。display識別子はASCII大小英数字/_/-の1–32文字。titleは1–80Unicode文字/320bytes、制御文字なし。

viewsは最大16件、id/title/placements必須、view idはentry idと同文法で一意。placementsはright/left/top/bottom/float/band-top/band-bottomの非空・重複なし最大7。targetsはtab/paneの非空重複なし最大2、default両方。assistant/requires_project defaultfalse、terminalはtext/markdown/htmlのoptional enum。配列の宣言順は保持する。旧terminal:{format}は読まない。

## 型 / 不変条件 / 予算
Entry/Documentはprivate wireを保持しread-only getterだけ公開。公開validated型へDeserializeを実装しない。private wire型でdeny_unknown_fields/typed shape/defaultを扱い、先にnative::parseした有界Valueをconsumeして検証する。Entry単独parseとDocument parseでscope/全field/上限を必ず検査する。公開Execution/viewデータは参照だけで取得し、外からEntryを未検証値で構築・変更できない。Serializeはprivate wireへ委譲しcanonical JSON/Valueを提供。

input/output64KiB、depth8/node4096。入力は生成前に検査、typed検証後にもcanonical outputを有界encodeしdefault膨張を拒否する。errorはInvalidJson/Shape/Version/Limit/Value/Scope等の固定enum、Entry/Execution/main_view/viewのDebugは本文を出さず件数/長さだけ。標準serializerとSerde deriveの診断は固定分類へ落としpayloadを返さない。

## 検証 / AC対応
- AC1: native/Node・main_view/views・allow/cwd/defaultの手製例でroundtripとcanonical確認、旧型/shape依存root audit。
- AC2: unknown/duplicate/strict types/UTF8/Unicode/finite/version/各予算と境界、project cwd/argsNUL/readonly構築/Debug、canonical default膨張を試験。全workspace compiler/clippy/fmt。
- AC3: production registration core exampleをfeature registrationのみで追加し--registrationを9入口目に登録、committed外部smoke、重要T1taskcheck/cross/fresh final/local commit。旧consumer/全製品未完了を明記しnative承認coreと結線へ継続。
