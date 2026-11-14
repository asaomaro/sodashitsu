# 決定記録

## D1: 既存parserのopt-in control拡張でquery/metadataを接続する
rootの133case/path50/整数・OSC・中断・C1の差を根拠とする。外側VT filterを増やすと二重の状態機械になるため採らず、元constructorとHandler既定dispatchを保持する。u32/区切り/成功理由は情報落ち前に取得する。ユーザー方針変更は不要。

## D2: context変更と通知をjournalに残しmetadataをcheap immutable snapshotにする
問い合わせ時点の配色/明暗とcheckpointの応答非重複を両立するため。大きいPaletteをOperation enumへinlineで置かず、metadataにArc<str>を使う。入力RISと新しいbatchのSession.resetを区別する。

## D3: 調査中にcursor option lifecycleを追加測定
research承認直後のdesignでquery cursorBlink optionのresetが不明だったため133番目の原典caseを採取。DECSTR/RIS後もoptionは保持されると確認しresearchとsources/baselineを更新。scope/ユーザー方針に変更はなく、設計の根拠を強めた。最終byte再採取をT1で行う。

## D4: mouseとcursor optionのresetを別stateとして設計する
query-mouse-transitionsの原典実測でDECSTR保持/RIS解除、query-option-lifecycleでcursorBlink optionは両reset後保持。構造設計に明記し、native描画フラグのresetでquery optionも消してしまわないようにする。

## D5: Mode変換とconvertEol optionの寿命を補完
T3結線でMode/PrivateMode::newがprivateとcompileで判明。変換表を複製せずFrom<u16>を公開し元newへ委譲する。VTEansi/hash/patchもT3対象へ追加。さらに原典setMode/resetからANSI20 convertEolがoptionであることを確認し、RIS後にも保持するsource寿命を対象にした。anchor不足によるunplanned lookupは計2（Mode変換API、ANSI20のoption寿命）としてcoding終了時に記録する。ユーザー方針は変わらない。

## D6: group2031のwrapper観測を1回にする
rootが原典のparams.includes契約とT3イベントを再点検し、重複2031でイベントが2回出る新規実装不具合を検出。core mode loopより前に1回だけ検査/通知し、各2031をnativeへ再処理しない。失敗実行→fix-only負対照→exact復旧を保存。原典照合の追加探索は不要。

## D7: OSC識別子だけの空bodyもmetadata経路へ通す
T3 R1 should1をrootの原典実行で確認した。終端前にsemicolonが無ければ全rawを識別子として解釈し、body空として同じイベントへ通す。原典133case内のtitle/cwd関連caseへ空bodyを含め、temporary135case実測の証拠と負対照も保存。元92caseとcase数は維持する。
