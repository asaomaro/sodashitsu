# 調査: JSON値と応答境界

## 調査の問い
- Q1: 原典のJSON値/応答/送信予算の契約は何か。
- Q2: ECMAScript数値/文字列/key順をRustで維持できるか。
- Q3: 深いJSONを有限のCPU/領域で扱えるか。既存RawValue訪問を単純に繰り返してよいか。
- Q4: 採用候補のAPI/依存/licenseと、比較fixtureの出所を固定できるか。

## 判明した事実
- F1: 元HEADは176b20258b2082fa92b70abebc07e08e3023caef/tracked clean。rootがextension.ts/ExtensionProcess/ExtensionHost/ExtensionApiを直読。4source hashとRust/Node versionはresearch-sources.json。調査はread-onlyでlive/state/原本を変更しない。
- F2: protocol/extension.ts parseExtRequest:354–405はJSON.parse→plain object/method/id/paramsを検査し、paramsをobjectとして返す。id数値はfinite、文字列は1–64 UTF16 units。JSON内のduplicateや数値はこの時点でJS値として解釈済み。現Rust request.rs:parse_requestはheaderのみ同等で、paramsのlexemeはRawJsonを借用して保持するという明示契約。
- F3: ExtensionApi.ts handle:187–201はhandler結果を成功の{type,id,ok,result}か失敗の{type,id,ok,error:{code,message}}へ写す。id undefinedならnullを返し応答しない。一般例外はinternal/internal error、RpcErrorはそのcode/message。ExtensionHost.ts:1040–1100のasync結果も同じ形。型はextension.ts:297–320。resultはunknownでありundefinedもあり得て、JSON.stringifyはそのpropertyを省略する（nullとは異なる）。
- F4: ExtensionProcess.ts handleItem/badLine:354–375はvalid headerで連続不正行をreset後にhandlerへ渡す。通常の未知method等はOutcome errorであり不正行加算ではない。send:380–418はJSON.stringify(line)+LFを1行としてUTF8 bytesを数え、512行/8MiBのoutboxへ送る。非破棄lineが収まらなければnot_reading停止、droppableならdrop。入力行は4MiB（extension.ts定数）。serialization内部例外はsend側の固定kind診断であり、不正行counterと同じではない。
- F5: [ECMAScript 2025 SerializeJSONProperty/QuoteJSONString](https://tc39.es/ecma262/2025/multipage/structured-data.html#sec-serializejsonproperty)はfinite数を数値の文字列表現へ、非有限をnullへ写し、文字列はUTF16/孤立surrogateを考慮してescapeする。[OrdinaryOwnPropertyKeys](https://tc39.es/ecma262/2025/multipage/ordinary-and-exotic-objects-behaviours.html#sec-ordinaryownpropertykeys)はarray-index keyの数値昇順を先に、そのほかのstring keyを作成順に並べる。JSON由来の値を扱う範囲ではgetter/proxy/toJSON実行基盤は不要。
- F6: [ryu-js公式docs](https://docs.rs/ryu-js/latest/ryu_js/)はECMAScript対応のpure Rust float formatter。取得した1.0.3のCargo.tomlはApache-2.0 OR BSL-1.0、MSRV1.71、no_std。通常依存は無し（no-panicはoptional、small featureあり）。buffer/mod.rsのsafe format_finiteは事前is_finite確認を要求する。pretty/mod.rs:55–115は-0を0へ、指数/小数の閾値をECMAScript向けに処理する。非有限JSONのnull化は呼出側が行う。version付きdocs URLはweb toolで取得できず、pinned local crate sourceでAPIを確認した。
- F7: probe-number.rsと一時manifestのryu-js=1.0.3/default-features=falseで4113数値を比較し不一致0。Node v26.13.1の固定bit-pattern seedから得た有限数の最短decimalと、raw decimalの丸め/±0/閾値/最大/最小subnormal/overflow/underflowを含む。probe-number-result.json/probe-number-Cargo.lockに記録。全f64の網羅やアプリ性能の成立は主張しない。workspace依存/実装コードはまだ変更していない。
- F8: probe-depth.mjsのNode v26.13.1ではarray/objectとも128/1024/4096/32768/131072段のparse→stringifyが成功し同じbyte数。現Nodeが浅いcall stackで失敗するという推測は成立しない。観測値probe-depth-result.jsonは言語挙動probeで、formal性能比較ではない。
- F9: 現RawJsonはRawValue構文検証＋borrow、string_utf16/to_json_string、array/objectの子RawValue訪問を持つ。serde_json1.0.154 de.rs:1102 ignore_valueはscratchを使う反復走査で深い構文を検証する。各階層で子のRawValueをもう一度得るだけの完全正規化は同じ子孫を繰り返し走査する。probe-visits.rsではdepth4096/input8193bytesに対し訪問するnested raw長が16785408bytes。depthの二乗の総量になるため単純な再帰/全階層再scanはCPU上限に注意が必要。probeはserde_json1.0.154、transitive itoa1.0.19/memchr2.8.3を使用し、結果txtに実build情報を保持する。
- F10: raw_json.rs parse_raw/RawJson/string_utf16/to_json_stringは孤立UTF16を保持でき、config/fields.rsはUTF16 key last-wins＋JS array-index順を実装済み。ただしconfig用のサイズ/typed fieldsへ限定したもので、任意paramsの全JSON正規化を実装したものではない。既定featureのstd-only境界を維持し、新しい値処理はopt-inが可能。

## 影響範囲 / 実現性 / リスク
prototypeは全て自前temp/target配下で動かし、追加常駐/JavaScript engineを作らない。数値候補はsafe APIを使えるが非有限guardは必要。構文はRawValueへ委ねた上で、構造の索引/反復処理/予算付き出力のどれを選ぶかdesignで決める。UTF16 key保持・duplicate last-wins・順序のためobjectごとの作業領域が必要。深さ制限だけで回避すると現Nodeの有効入力との拒否差が大きくなる。

## 実装アンカー
- A1: crates/protocol/src/raw_json.rs RawJson/parse_raw/UTF16 API。borrowed構文証明を起点に値正規化を新moduleへ置ける。既存訪問は全木を無制限に繰り返さない。
- A2: crates/extension-host/src/request.rs Request/RequestId/RequestError、crates/extension-host/src/flow/{mod,outbox}.rs Outbox、processのtry_send_line。header/不正行意味とLF/queue所有を接続する。
- A3: 原典ExtensionApi.ts handle:187–201、ExtensionProcess.ts send/badLine/handleItem、protocol/extension.ts ExtLine/parseExtRequest/定数（F1 hash）。fixture captureはrootがbody不変のextract/型消去とNode builtin値を実行し、Server entrypointをimportしない。
- A4: pinned registry ryu-js1.0.3 Cargo.toml/src/{buffer/mod,pretty/mod}.rs。safe Buffer::format_finiteとfinite guard。Cargo manifests/lock/featureはdesign後に変更する。
- A5: scripts/smoke/.aidev/config.yml、既存request_smoke/flow_smoke/fixture、README/AGENTS/docs/compat/progress。新しい終了するrelease smokeと外部worktree全configured smokeへ拡張する。

## designへの申し送り
RawValueで入力の妥当性を確定し、そこからの構造索引と反復処理で再scanを抑える案を比較する。index/stack/fields/output/一時文字列を含む有限予算と、allocator overheadやRSSとは異なることを明示する。normalizerとresponse builderがそれぞれ大出力を複製する場合も予算へ含める。上限超過では部分JSONをoutboxへ渡さず、not_reading停止/明示拒否の責任を上位へ残す。idなし/undefined resultは正しく省略し、business errorをbad-linesへ算入しない。
