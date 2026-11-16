# 決定記録

## D1: 凍結したrenderer producerを単独契約で作り、結合は04/親へ残す
- 背景: 02-runtimeは現在Source/実service/所有IO/認証HTTP/WSをreview済み。親tasksは03を固定page/renderer/port/無害化/escapeのproducer、04をVue/実API/SDK/操作のconsumerとして分割している。
- 決定: full/autonomousでT1〜T4を直列実装し、重要taskcheckと各local commitを行う。再分割/親scope再決定はしない。T5は正式test/cross/fresh review/外部起動確認の確認taskで、coding承認時には未チェックでよい。product差分を持たないT5をtask_checksへ加算しない。
- 理由 / 代替案: まず有界protocol/bridge→static renderer→script renderer→固定build/HTTP/header/parent FrameHostへ接続する。T2/T3時点の純粋codec/DOM producerと、T4以降の実served frame/CSP/browser検証を区別する。未実装のrendererや認可を固定成功で隠さない。
- 影響: child03は実DOM/隔離frame単独契約を確認し、実SDK/current API/served Vueの全結合・backend frame.readyとbody/accepted operationの順序は04/親で閉じる。scriptのhard OS CPU/heap隔離や全navigation要求の事前遮断を保証しない。途中push/PRはしない。

## D2: pageごとに自己完結bundleを作り、script bridgeは固定inlineだけを配布する
- 背景: script pageのscript-srcはunsafe-inlineだけでself/evalを認めない。Vue appとshared chunkへ分割するとこのCSPを満たせない。
- 決定: web/src/display-frame/を親architectureどおり使い、通常Vue build後に別の自己完結IIFEを作る。staticは固定JS、script bridgeは固定HTMLのinlineへ埋め、作者本文/nonce/資格情報をbuildへ埋めない。固定public pathは/display/static.html、/display/script.html、/assets/display-static.jsとし、scriptの外部JS入口は公開しない。nonceはfragment、主画面はframe-src selfだけ追加、frameごとの専用CSP/Permissions-Policy/headerを使う。
- 理由 / 代替案: 作者scriptのためにmain CSPを緩めたり、unsafe-evalやNodeの実行物をbrowserへ持ち込んだりしない。Marked18.2.0/DOMPurify3.4.18はstatic frame側へ限定し、実依存/lock/licenseをrootが照合する。
- 影響: public whitelist/embedded current web/distをT4で実結線する。03のbrowser testは現物のasset/HTTP header/DOM/MessagePortで判定し、管理資格情報/実API呼出をframeへ与えない。Vueの表示面/設定dialog/PTYのfocus制御は04のconsumerへ残す。

## D3: frame境界はnativeのdepth/node定義に合わせ、source非対応時は全dataを拒否する
- 背景: Rust protocol::jsonはroot depth1、値node4096で数える。browser標準reviver context.sourceが無い場合、数値のないpayloadでもscript rendererを対応済みと扱えない。
- 決定: T1はroot depth1/max8とduplicate key/UTF8/node/byteを先に検査し、標準source付きreviverだけでunsafe integerをBigIntへ復元する。bootstrap公開channelは固定mode/nonce/protocolだけ、親window/source/origin/一portを照合し一度で除去する。作者本文はbound portの一回renderだけ。
- 検証: pure19件とtypecheck成功。source/origin/nonce/一回render/整数精度/source非対応/depthの7保護を個別変異し、再transformした指定testが実FAILEDとなるrawを保存、exact bytes/SHA復元後19件再成功。最初のsource非対応負対照で数値なしpayloadの検査不足が判明したためそのassertを追加して再確認した。T1独立taskcheckは指摘0。実page/DOM/CSPはT4/T5で検証する。
- 影響: T2〜T4は現在codec/child bridgeを直接使う。旧wire/Number丸めfallbackを持たない。

## D4: staticはprofile後のDOMを狭め、文字列fieldを損失なく扱う
- 背景: 指定版Marked18.2.0（MIT/Markdown notice）とDOMPurify3.4.18（Apache-2.0選択、unmodified）をregistry/実package/source/licenseでroot照合した。公式Markedは無害化器でない（https://marked.js.org/）。DOMPurify実source1323〜1390付近ではUSE_PROFILESがALLOWED_TAGS/ATTRを上書きするため混用しない（https://github.com/cure53/DOMPurify/blob/3.4.18/dist/purify.es.mjs）。
- 決定: HTML profile→DocumentFragment→明示HTMLtag/attribute/URL/CSS正許可→node10000/depth64の順で検査し、検査後はDOMのまま挿入する。Markdownも同じ経路。外部resource/作者JS/handler/autofocus/styleタグを除き、画像はraster dataのみ、styleは限定grammarとする。
- フォーム: data-soda-actionを現在の明示属性とし、buttonのvalueはdata.value、formは文字列fieldとsubmitterを送る。data-soda-valueなど別alias/最後の値勝ちは設けない。重複/File/不正/over-budgetは操作無し。literal name/submit/getAttribute等を失わないよう、PurifyのbeforeSanitizeElementsでnativeprototype callでcontrol名だけ一時除去し、無害化/検査後に生存する通常controlへliteral属性だけ戻す。信頼handlerのform.getAttributeもnative call。DOM文字列の再parseや作者code追加はしない。
- 検証: 実Chromium DOM7件＋T1pure19件=26件、typecheck成功。8保護（tag/CSS/trusted action/重複field/node/depth/literal名/Markdown sanitizer）を一箇所ずつ変異し、毎回fixtureを現物からIIFE rebuildして指定FAILED/raw/exact SHA復元を保存した。T2独立taskcheck指摘0。実HTTP/frame sandbox/CSPはT4/T5で確認する。
- 調査: native repoにはdocs/extensions.mdが無く、凍結sourceのdocs/display.mdから明示属性を再確認した（read only）。このアンカー再探索をunplanned_lookups 1件として数える。Playwrightのdriver自体がgetAttribute/__proto__を扱えない観測は、実pointer座標とJSON文字列でbrowser内の操作結果を取得し、製品の変換/aliasへ持ち込まない。
- 影響: package/lock/public licenseを固定。dist/license/HTTP接続はT4で行う。native API・SDK・Vue統合を本producer試験で代弁しない。

## D5: script APIとEscapeは作者より先に固定し、同realmの限界を維持する
- 背景: script-htmlは任意inline JSを使うが、親の認証/terminal/host objectは渡さない。bridgeと作者は同realmなので自己申告を認可に用いない。
- 決定: 一回render前にimmutable soda.action(name,data?)とtrusted Escape captureを設置し、作者inlineを文書順に起動する。外部script srcをloaderへ変えず、受信はhost/source object無しのmessage event dataだけ。close後のaction/dataと重複renderを拒否し、作者error/rejectionは固定failedのみ。JSON.parse/BigIntと数値判定を作者前に捕捉し、標準sourceの整数精度を保つ。
- 検証: script実DOM6件＋static7＋pure19=32件とtypecheck成功。Escape順/信頼key/close後操作/数値helper/外部loader/作者error/close後dataの7負対照を各現物IIFE rebuildして指定FAILED/raw/exact SHA復元後32件再成功。T3独立taskcheck指摘0。実opaque origin/CSP/port/ping/navigationはT4/T5へ残す。
- 影響: 作者APIの入力はfalseで拒否、成功trueはbridgeへのhandoffのみでserver/拡張実行済みを意味しない。CPU/heap hard limit・作者のnative form submitは保証しない。

## D6: 固定page/専用HTTP policyと一window/port ownerを実接続する
- 背景: renderer producerが揃ったため、作者本文をpublic HTMLへechoせず、固定pages/現在bundle/nonce fragment/一回channelを接続する。
- 決定: web/scripts/build-display.mjsが自己完結IIFEを別buildし、staticは固定JS、scriptは固定inlineだけを配布する。固定page/sourceとtracked web/distを埋め込みwhitelistへ追加し、main CSPはframe-src selfだけ追加。frame専用HTTP CSP sandbox/Permissions-Policy/no-store/nosniff/no-referrer/frame-ancestors selfを設定する。frame responseはXFO DENYを付けずCSPで同origin祖先だけを許可する。
- owner: FrameHostは期待window/opaque origin/nonce/protocol/mode/first loadとhelloを揃えて一portを渡し、bound後のwindow messageを外す。blank ready→consumerの明示一render、bounded action/data、trusted Escape/第二load閉鎖、visible2秒ping/one pending UUID/10秒無応答を所有する。hide/visibilitychange/closeは時計・pending・port・intervalを回収し、旧callbackはclosedで拒否する。native target/grant/実API/Vue focus/cooldownは04の所有。
- 検証: 実Rust release server/現物固定pageと実MessageChannelのbrowser10件、assets3件、前taskの不変更pure/DOM32件で本子45 unique。型/fmt成功。T4の9保護（親source/origin/nonce、一render/二回load、visible限定、main/static/script HTTP policy）を一つずつ現物rebuildし指定FAILED/raw/exact bytes-SHA復元、全browser10/asset3を復元後成功。T4 delegated taskcheck指摘0。
- 調査/試験: HTTPの明示routesも更新が必要なことをhttp.rsで再探索したためunplanned_lookupsを更に1件（本子計2）。初期fixtureのMessageChannel tapは非同期bind前に元へ戻して観測できていなかったため、parent fixture lifetimeで保持へ直した（製品へinstrumentationなし）。CSP検証はsubstringではself+unsafe-inline追加を検出できないため、script-src/sandbox directiveの正確集合を検査する。偽bootstrapは本物opaque別window/不正nonce/mode/protocolと同source FIFO probeで、originは限定synthetic入力で独立に確認する。
- 影響: 実Rust/Node作者→native API/body/ready→Vueの結合は04/親まで未受入。新固定page入口の恒久smokeは04/親の全結合と一緒に追加し、03ではcommitted独立worktreeの固定asset/実browserをscoped smokeで起動する。

## D7: 正式keyboard受入でstaticへのTab不可を検出し、modeごとに初期tabIndexを分ける
- 背景: 初回cross指摘0と45 unique/91dc71c外部4入口GOの後、正式testでstatic formのTab到達→Enter送信を追加し実FAILEDを捕捉した。script用tabIndex=-1をstaticにも適用していた。test-result/rawを先に保存し、test sent_back→unapprove coding→coding startで差し戻した。
- 決定: FrameHostの初期tabIndexだけstatic=0/script=-1へ訂正する。scriptの明示engage/overlay/focuscooldownは04のまま。staticは親headから通常Tabでformに入れ、Enterで現在portへstring fieldsを送れる。
- 検証: actual served static form/新keyboard/script Escapeの3件成功。修正1行だけを外し現物Host fixture再buildで同じkeyboard testのFAILED/raw/exact bytes-SHA復元、再3件成功。T4 round2修正独立点検/cross round2修正再reviewとも指摘0。新testはT5の正式確認範囲で、架空taskを作って点検上限をresetしない。
- 影響: 正式受入は46 uniqueへ増える。初回外部smoke91dc71cの10browserは新keyboardを含まないので保持し、修正commitを外部で現在sourceから検証してから受入する。Rust/固定frame bundleは不変更。raw出力の末尾空白等は原本保持し、product差分のgit diff --checkは成功。
