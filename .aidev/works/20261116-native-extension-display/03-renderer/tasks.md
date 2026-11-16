# 子タスク: 固定renderer / 隔離frame producer

## 実装方針 / 順序
親design/architectureと03の凍結境界を継承し、rootが直列でprotocol/bridge→static→script→固定build/HTTP/FrameHostを実装する。子の下に再分割しない。各重要taskを独立点検/修正/検証してlocal commitし、途中push/PRはしない。T5はtest/reviewで消化する確認taskとする（D1）。

## リスク / 留意点
- CSP/sandboxはmain/static/scriptを混同しない。opaque origin nullだけを信用せず、source window/nonce/最初のload/readyと一回だけのportを検査する。bound後のwindow messageやclosed/旧世代portを採用しない。
- Markedは無害化器ではない。DOMPurifyのHTML profileと明示tag/attribute/URL/CSS許可、node10000/depth64、trusted form/action preventDefaultと有界string fieldを合わせ、検査後に未検査markupを足さない。textはtextContent。
- script bridgeは作者より先の固定inline、soda.actionとmessageだけを提供する。管理/terminal/host objectや資格情報を公開しない。64KiB data_jsonのunsafe integerは標準reviver source→BigInt、非対応ならunsupported。Numberへ丸めるfallback/旧quirk/polyfillは作らない。
- bridgeと作者は同realmなので自己申告を認可に使わない。CSPで許すinline作者JSはCPU/heapのOS上限ではなく、navigation検知も要求の開始前の全面遮断ではない。script sandboxはallow-scriptsだけで、native form submitではなく作者のsoda.actionを使う。
- 親FrameHostはDOM/port/期待windowとlifetimeを所有し、escape/navigation/表示中pingの低水準出来事をconsumerへ渡す。Vueの明示engage/disclosure/dialog/3回focus cooldownとPTY/IMEの結合は04で所有する。

## テスト方針
T1〜T4は公開protocol/安全/所有を変更するのでtaskcheck、T5の確認だけはcrossへ。最後のcross/fresh finalと修正差分の再reviewを省かない。T1はpure boundary/codec、T2/T3は型と単独renderer契約、T4〜T5で現在buildの実served page/header/CSP/opaque DOM/MessageChannel/本文描画/実button-form/escape/旧port/navigation/pingをブラウザ側で確認する。実API/current grant/SDK作者→Vueの全結合を本子で代弁しない。

実装済みコードを使うscoped/staticとcommitted外部起動確認を行い、理由のない全58browser/全21smokeの反復を避ける。新入口の恒久smokeは04/親の全結合と一緒に育てる。保護の負対照は一箇所ずつ実rebuild/指定FAILED/raw/exact bytes-SHA復元し、その間は他edit/build/reviewを止める。browserで見える成功はDOM/大きさ/focus/実受信messageで判定し、別の試験クライアントの到着で代用しない。

## タスク
- [ ] T1: 現在frame protocolと一回のbridge bootstrap producerを実装する
  対象: 親research A6/A7、architecture Vue/frame、02-runtimeの現在limits/DTO、web/src/protocol.tsのuuid/text/object、new web/src/display-frame/{protocol.ts,bridge.ts}とpure tests
  依存: なし
  AC: AC3, AC6, AC7, AC-I3, AC-I4, AC-I5
  検証: strict version/mode/nonce/message shape、render content2MiB/action8KiB/data_json64KiB/depth8/nodes4096、unsafe integerの正確なBigInt/非対応拒否、source-window/期待origin/一度のport/initとclose、本文/管理資格情報を公開window bootstrapへ載せない。author API/DOM rendererの実結線はT2/T3/T4へ残し、成功stubは作らない。
- [ ] T2: text/Markdown/HTMLのstatic rendererとtrusted actionを実装する
  対象: 親research A6、design static policy、new display-frame/{static.ts,sanitize.ts}、web/{package.json,pnpm-lock.yaml,public/THIRD_PARTY_LICENSES.txt}、static pure/DOM tests
  依存: T1
  AC: AC3, AC6, AC7, AC-I3, AC-I5
  検証: rootが実Marked18.2.0/DOMPurify3.4.18のAPI/依存/licenseを照合、HTML profileと明示allowlist/外部URL・dynamic資源・CSS外部参照拒否、textContent/無害化後のDOM、node10000/depth64超過の固定失敗。form/buttonはpreventDefaultし明示action/string fieldsだけを送る。script/inline handler/autofocus/偽host objectを許可しない。実served CSPはT4/T5で確認する。
- [ ] T3: script rendererと限定soda API/data受信を実装する
  対象: 親design script policy、new display-frame/script.ts、T1 bridge/codec、script producer tests
  依存: T1, T2
  AC: AC3, AC6, AC7, AC-I3, AC-I4, AC-I5
  検証: fixed bridgeが先に起動し、その後一度だけ作者HTML/inline scriptを挿入。soda.action(name,data?)とmessage受信だけを提供し、親DOM/管理/terminal/資格情報を渡さない。標準reviver sourceのunsafe integer/BigInt、作者実行前のtrusted Escape capture、ping応答/close、stale port/未知data拒否。script sandbox native formは提供せず、同realm自己申告を認可根拠にしない。actual served script/CSPはT4/T5へ接続する。
- [ ] T4: 固定build/HTTP CSPと親FrameHostを実際のpageへ接続する
  対象: 親research A6/A7/A9、web/vite.config.ts/package.json/new scripts/build-display.mjs、display-frame/{entry-static.ts,entry-script.ts,host.ts,page templates}、tracked web/dist、server runtime/assets.rs、frame/asset/browser scoped tests
  依存: T1, T2, T3
  AC: AC3, AC4, AC6, AC7, AC-I3, AC-I4, AC-I5
  検証: static固定JS/script固定inlineの自己完結出力・CSP/Permissions-Policy/no-store/nosniff/no-referrer/frame-ancestorsとpublic whitelist、mainはframe-src selfだけ追加。source/nonce/opaque origin/first load/readyで一度portを渡し、後のwindow message/旧portを拒否。hostはclose/navigation/escape/visible pingの実lifetimeを持ち、native APIやVue/PTYへ依存しない。親へrender/data/action/失敗/閉鎖を有界な現在型で渡せることを、実served DOMで確認する。
- [ ] T5: renderer単独の正式browser/scoped/cross/fresh reviewと引継ぎを完了する
  対象: T1〜T4のproducer、web/tests/new display-frame.spec.ts・harness/Playwrightの限定入口、test-result/review/walkthrough、committed外部smoke、親進捗
  依存: T1, T2, T3, T4
  AC: AC3, AC4, AC6, AC7, AC-I3, AC-I4, AC-I5
  検証: test/reviewで消化。actual current bundle/served pageのCSP/DOM/port/無害化/64bit値/偽frame/旧port/2回目load/escape/ping/フォーム操作を利用者側で観測し、必要な負対照/strict verifyと独立最終reviewを保存する。real native API/body/frame.ready/SDK→served Vueの全結合は04/親へ明示し、次へ自動前進する。
