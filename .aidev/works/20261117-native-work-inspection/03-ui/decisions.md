# 決定記録

## D1: unitの実配置にアンカーを訂正する

T1開始時に既存file-client.test.tsをsrcで探したが不在だった。vite.config.tsのtest includeとrg --filesでweb/tests/*.test.tsを確認し、新unitの対象をその場所へ訂正した。scope/仕様は不変更、coding unplanned_lookups=1として数える。

## D2: native dialog/Appの検証は既存の実served browserを使う

既存Vitestはnode環境で、DOM/component用libraryを持たない（T1でvite.config.ts/package.jsonを直接確認）。T2の対応component/App unitを文字列検査や新DOM模倣へ置き換えず、既存Playwright harnessの実server/served production Vueでまず小さいsmokeを追加する。T3は同じfixtureを使って遅延/IME/focus/PTY/相互作用と恒久smokeを拡充する。scope/依存は不変更、testの前倒しだけ。ブラウザのbackground復帰は明示openではないため、WorkClientのvisibleへlogical modal openを渡し、tab復帰だけでinspectを送らない。
