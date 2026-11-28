# レビュー記録

## タスク点検ログ

- T1 R1: CHECK: ok / FINDINGS: 0。製品の画像optin gate・実Mux/PTY・ACK/realmとpermit試験の固定差分を別contextのTerra mediumで静的点検。実行結果は担当のrelease build後に確認する。
- T1 root補足: height=1のPNGを同じcursorへ続けると後のPNGが前を上書きするため、実2資産/64KiB超え試験のfixtureだけに画像間CRLFを追加。既存のcursor規則を変えず、修正済みfixtureをcross/fresh finalへ含める。静的点検のみを実行成功とは記録しない。

- T2 R1: CHECK: ok / FINDINGS: 0。Webの3受信/引継ぎ経路・可視引継ぎ、WS生成時のbinding捕捉、deadline/終了後のcurrent、TerminalPaneの開始前/await後と最新applyだけのclear、同期画像採用と受理済みrAF/Blob寿命を独立点検。rootでも全対象差分と負対照のassert・復元cmpを直読した。
- T2 root補足: DOM fixtureのsignatureだけのPNGを、既存の有効70byte PNGへ訂正しDOM正例3件を再確認。画像画素ではなくtile/所有/解放の観測として記録する。可視引継ぎ待ち中の新commit→handover.render→最新snapshot再試行のunitを追加して成功。production sourceはR1後不変更、最終fixtureをcross/fresh finalへ渡す。

- T1実行確認: build-v2/fmt exit0、新規実Mux2件成功と既存境界/lease2件の成功（source同一）をrootが確認。timeout-outputにもCRLFを足し、promptが画像を置換するfixture前提を是正。productのcursor/画像判定は変えない。T1を完了とし、配布検証とB停止はT3で統合する。
