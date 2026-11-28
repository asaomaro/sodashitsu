# レビュー記録

## タスク点検ログ

- T1 R1: CHECK: ok / FINDINGS: 0。製品の画像optin gate・実Mux/PTY・ACK/realmとpermit試験の固定差分を別contextのTerra mediumで静的点検。実行結果は担当のrelease build後に確認する。
- T1 root補足: height=1のPNGを同じcursorへ続けると後のPNGが前を上書きするため、実2資産/64KiB超え試験のfixtureだけに画像間CRLFを追加。既存のcursor規則を変えず、修正済みfixtureをcross/fresh finalへ含める。静的点検のみを実行成功とは記録しない。

- T2 R1: CHECK: ok / FINDINGS: 0。Webの3受信/引継ぎ経路・可視引継ぎ、WS生成時のbinding捕捉、deadline/終了後のcurrent、TerminalPaneの開始前/await後と最新applyだけのclear、同期画像採用と受理済みrAF/Blob寿命を独立点検。rootでも全対象差分と負対照のassert・復元cmpを直読した。
- T2 root補足: DOM fixtureのsignatureだけのPNGを、既存の有効70byte PNGへ訂正しDOM正例3件を再確認。画像画素ではなくtile/所有/解放の観測として記録する。可視引継ぎ待ち中の新commit→handover.render→最新snapshot再試行のunitを追加して成功。production sourceはR1後不変更、最終fixtureをcross/fresh finalへ渡す。

- T1実行確認: build-v2/fmt exit0、新規実Mux2件成功と既存境界/lease2件の成功（source同一）をrootが確認。timeout-outputにもCRLFを足し、promptが画像を置換するfixture前提を是正。productのcursor/画像判定は変えない。T1を完了とし、配布検証とB停止はT3で統合する。

- T3/root原因確認(D6): 履歴の頭部除去時にwidgetのbaseYとnative historyが1行ずれることを実snapshot replayで再現。T2を再開。これは画像の配置・履歴復元に影響する製品不具合として扱い、test前提の修正と区別する。独立T2R1の0件を後から書き換えず、変更差分をR2へ渡す。

- T2 R2(D6): CHECK: ok / FINDINGS: 0。別の新規contextのTerra mediumがNativeDisplayの新規履歴照合規則全体、public xterm・通常/代替・容量trim、実capture回帰と実xterm selectionを独立点検。productionと既存render契約の整合に残指摘なし。rootも履歴条件・原始replay値・負対照・復元cmpを確認した。T2を再完了とする。

- cross R1: CHECK: ok / FINDINGS: 0。実装と別の新規contextのTerra mediumが、Bの有界optinからWeb描画/current、画像資産とACK/取消、D6の行対応、実SSH fixtureと配布asset/恒久入口を横断点検。candidate app.jsのSHA一致も独立照合。T3の最終一連操作と関連回帰の契約に残指摘なし。

## 最終レビュー R1 · rootの要件・価値・一次照合

- coverageはAC10/10、task3/3、gap0でtasks時から増減なし。受入の入力出所はrequirements→design→各試験の対応で辿れる。実行結果はtest-resultの最新v2節を根拠とし、旧候補や途中のfixture失敗を完了証拠へ混ぜない。
- ゴールの「選択したSSH先の図と文字を読み同run作業へ戻る」は、正規picker・同UUIDの別A/B・実PTY/OpenSSH・配布Chromiumで画像と入力を確認している。単なる画像付きwireの受信だけを価値達成としていない。追加の画像画面・承認・常時ポーリングは作らず、既存の端末操作を継続する。
- rootがresearchで公式iTerm2原典と固定TypeScriptの画像/端末Registry、現行Rust parser/セル/WSのactor/lease/取引枠とVueを直接照合した。規格のセル指定subsetと既存上限だけを利用し、旧版quirk・形式互換・ファイル/外部URL取得を加えていない。D6は原始フレームと実widgetの1行差を直接照合した修正であり、規格を推測して挙動を変更したものではない。
- 認証は現在の通常actor/lease/pane/run、Aのscope/物理接続、Webの呼出し時currentと採用済みsnapshotで保護する。B optinの拡張を別roleやmanaged helperの入口へ広げない。画像が無い時は既存文字とACK/入力経路を使い、常時の画像ポーリングを増やさない。正式性能/他OS/Kitty/Sixel/TUI画像の未検証を今回の受入に含めない。
- 新しいcontextのTerra mediumによる全差分のfresh final結果は後記する。

## 最終レビュー R1 · 独立fresh final

- must 0 / should 0 / nit 0、指摘なし。実装担当・taskcheck/crossとは別の新規contextのTerra mediumが、要件/設計と全製品差分、描画所有/期限/資産、D6の履歴条件、fixture・文書・最新v2受入/外部smoke記録、規約を点検した。外部原典照合と試験の重複実行は行っていない。原文は `.git/aidev-notification-fixtures/remote-inline-png-fresh-final.md`。rootの要件/価値/一次照合と合わせてreview通過。walkthroughはcurrentの非自明な所有と行対応を説明するため用意した。

- 着地用文書の差分再点検: 同fresh contextが親T13.01/progress、既存端末リンクのdeliver済み根拠、ACチェックと最終749件/外部smokeの整合を再確認。追加must0/should0/nit0。製品変更・再試験なし。
