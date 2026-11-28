# 判断記録

## D1 選択したSSH先のGit閲覧から端末復帰までを一つの作業にする

親計画T9.04で、Linux通常TUIの遠隔補助操作が残っている。先行作業で登録済みSSH先の端末操作とローカルTUIのGit閲覧を受け入れた。遠隔WebでのGit閲覧も受入済みで、通常TUIのSSH先Git閲覧はその対象外だった。今回の受入は、選択済みSSH先で既存の `Ctrl+B G` から四つのGit読取りを使い、閉じて同じ現在runへの入力を続けるところまでとする。親台帳ではT9.04の範囲を扱う。 [親計画](../20261115-native-sodashitsu/tasks.md#t9) [遠隔Web Gitの要件](../20261128-native-web-remote-git-review/requirements.md#対象外) [今回の要件](requirements.md)

## D2 designの前にresearchを挟む

通常TUIの遠隔Git拒否と現行の四つの読取り先は主担当が製品ソースで確認した。要件は利用者に見える操作と対象の境界までを定めた。既存のTUI画面、遠隔Webで受け入れた認可・読取り、および通常TUIの遠隔実行確認をどこまで使えるかはresearchで確かめる。調査対象は読取りと取消の所有、接続/PJ/runの更新を画面が観測できる範囲、固定TypeScriptとの対応、実観測の条件。一次資料の照合と工程の判定は主担当が行う。 [拒否の入口](../../../crates/tui/src/view/tab.rs#L326) [Git読取りの入口](../../../crates/tui/src/connection/git.rs#L170) [今回の調査項目](requirements.md#researchで確かめること)

## D3 要件の独立点検

別のSol mediumコンテキストのR1で、観測した対象交代後の表示済み旧結果の扱いと、取得中表示の検証条件が不足すると指摘された。既存AC3/AC4に最小追加し、ACは10件のままとした。R2は指摘0。観測していないPJ往復や同パス実体の連続性を保証する要件へ拡張していない。 [R1](evidence/doccheck-requirements-r1.md) [R2](evidence/doccheck-requirements-r2.md)
