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
