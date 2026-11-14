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

## D8: C1 introducer/executeは未完了stringを先に取消する
元のparser anywhere規則を踏まえ、C1正規化時にST以外にはCANを先行させる。ESC表現だけだと未完了OSC/DCSを成功終端して余分な応答を出すため。既存query-c1-controlsへ中断中のCSI/INDを追加し原典133件のまま検証する。第二parserは増やさない。旧alias移行に必要なexampleのメソッド名変更だけT4で行い、機能smoke拡張はT5で行う。

## D9: private66をAPP_KEYPADへ結線する
T4の実Session gold比較でquery-modes-set-privateの66がRESETとなり原典SETと不一致。native PrivateMode mappingではUnknown66なので、query有効時だけ既存APP_KEYPAD bitへset/unsetを結線する。原典のquery表の通りで、kernel defaultは維持。T3の点検上限後に見つかったためT4点検と最終reviewで関連mode不変条件も確認する。

## D10: radix数字部の符号を拒否しdecimalを維持する
T4 R1 should1を原典実測で確認。radix_valueだけ先頭+/-を拒否してからfrom_str_radixへ渡し、decimalの+2/1e+1/-0は従来通りf64経路にする。既存query-color-numeric-indicesを拡張、本文133case数は維持。負対照とexact復旧を保存。

## D11: local履歴を維持して次の実メモリ比較へ進む
- 利用者指示により全taskのlocal commitを保持し、途中push/PRは行わない。remote未設定、tracker noneで外部ticket/default branch着地比較は対象外。初期base c071a1aからの製品差分全体を今回の規模に計上する。
- 242tests/13外部smoke/最終review0を確認し本workを段階受入する。親T3/全体ACは閉じず、有限engineの実メモリを早期比較してからlive/ANSI/PTYを進める。
