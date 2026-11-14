CHECK: ok
FINDINGS: 0

must: 0 / should: 0 / nit: 0

独立最終レビュー。対象は d7cd8e1..0285801 と現時点の未コミット検証・工程記録。新規の指摘、既存問題として別掲すべき指摘ともになし。[conv:-]

要件・価値: blink/overline/OSC8論理下線とmode45を実Sessionの状態と公開観測へ結線し、旧4残差を解消する宣言範囲に合う。92case×2profileの87一致/5response残差、有限Session、live/ANSI/query/metadata/PTY/UI未完了、親T3未完了の説明は整合している。design AC3とtasksの件数修正も確認した。

実装: VTEの3hookは既定false/no-opで元のdispatchへ戻り、色引数は元iteratorが消費する。C0 LF/VT/FFだけを任意hookに通し、INDは別経路のまま。kernelの単調enable、private45、BSのpending/margin/row条件、DECSTR/RIS、current extended dataを保持するcursor復元を確認した。

上流点検の申し送り: design/architecture/tasksにgrid/row.rsが含まれ、Rowをtrueにするwrapline経路はcompat enable時だけ。Rowのnew/from_vec/reset/clone/Eq/serde、行のscroll/rotate/swap、非reflow resizeと両bufferの移動、EL/ED/DECALN/C0解除経路まで確認した。Storageは計算した添字でVec::swapし、旧4word固定コピーを残していない。Row40bytes/既存cacheの説明も総allocation保証と混同していない。

T4 R1修正: write_at_cursorはleading/trailing両wide内部placeholderをEXPLICIT_SPACEから除外する。wide glyph/placeholder生成と上書き時の幅flag解除、明示space/null/tab/結合文字のBS末尾判定を併せて確認した。edge-wide-trailer-overwriteと既存reverse-wide-gapの回帰・fix-only負対照・exact bytes復旧が記録されている。

公開API・資源: Attributesのu32/new boolとcanonical wrapped_from_previous getterが実kernelを借用観測する。projection予算は実CellDataサイズとtext/link payloadを事前計上する。write/resize admission、sticky response poison、checkpointの操作再生/応答排出/未取得応答復元に新しい無制限状態やhost実行経路は追加されていない。split/checkpoint比較は通常/代替のhistoryを含むcell/flags/URI/cursor/modeと独立Row情報を検査する。

規約・検証: regression-negative-controlの生ログ、fix-only再ビルドと復旧記録を確認した。[conv:regression-negative-control] 記録上workspace fmt/default check/all-features all-targets clippy/releaseが成功、227 tests（compile-fail 2含む）0失敗0ignore、外部commit0285801 worktreeの既存13smoke成功・root設定exact bytes復旧。既に完了した全体試験は再実行していない。

範囲制約: 原典repository、source-map/referenceのprimary copy、外部source照合は行っていない。原典47case不変/92case全byte採取一致/依存license・hash・patch一致はrootの監査記録を前提とし、本レビューでは内部実装・契約・証跡の整合を独立に評価した。製品全体の完全互換、実機OS、RSS削減を承認するものではない。
