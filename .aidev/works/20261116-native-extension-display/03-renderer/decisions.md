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
