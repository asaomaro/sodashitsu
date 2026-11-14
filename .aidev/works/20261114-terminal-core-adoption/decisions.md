# 決定記録

## D1: 親T3を端末状態とPTY所有の片に分けfull/autonomousで開始
- 背景: 利用者は全taskをaidevで自律継続、taskごとのlocal commit、最後だけpushと指示。controller workは2a65870で着地、親T1/T2は受入済み、crates/terminalとptyは現物でも未実装。
- 決定: 次は親T3/W1bの端末状態採用比較と最小adapterを独立workにし、PTY/OS所有/handoffは別片へ分ける。正確性・互換・外部依存の変更なのでlightではなくfull、対話確認を繰り返さずautonomousを採用。charterは無いので親AC5/13/16を入力にする。
- 理由 / 代替案: 端末とOSプロセス所有を同じ巨大差分へ混ぜない。比較だけで親T3や製品TUI/画像操作が完成したとはしない。採用済み親設計を前提とし、具体APIと実証範囲はresearch/designで決める。
- 影響: dependsOnはdeliver済みbinary-frame-compatとcontract-baseline-inventory、親workのdeliver依存を置かず循環を避ける。rootが原典比較と一次資料照合、独立agentはdoccheck/taskcheck/final reviewの内部整合性を点検する。次工程はresearchを推奨。

## D2: alacritty kernelを有限sessionとして段階採用
rootの原典/候補直接比較を根拠に、3つのopt-in hookを所有コピーで保守する。native vt100よりmode/属性の欠落が少なく、geometry差を小さいhookで減らせた。両候補ともdrop-inではない。まずbounded-input state adapterと内部replay checkpointを提供し、無期限live/ANSI wire serializer/metadata/query/画像等は次の互換workで実装する。親T3を完了にしない。累計予算を持つこの層を製品paneへ結線することは禁止する。これは機能廃止や新製品制約の承認ではなく、未結線の内部層の技術判断である。

## D3: owned診断出力の増幅防止
T4実装中のroot自己点検で、共有OSC8 URIを全cellへcopyするprojectionが巨大化することを発見。生成前にmetadata+text/link payload8MiBを検査しObservationBudgetを返す。借用観測は維持、原典機能/製品制約の変更ではない。独立R1は0だが追加変更をR2で点検する。

## D4: virtual workspaceの整形対象
全体検証でcargo fmt --allはexcludeしたworkspace外path依存も対象にし、upstream既存様式との差を報告した。source改変は行わずraw workspace-fmt.txtへ保存。fmt --excludeオプションはこのcargo-fmtに存在しない（raw workspace-fmt-owned.txtは後の有効commandで更新、unsupported argvは記録のみ）。cargo fmt -- --checkで全workspace memberを確認し、固定外部sourceは別途hash/patch監査する。製品コード起因の失敗ではないためcoding差し戻しは不要。
