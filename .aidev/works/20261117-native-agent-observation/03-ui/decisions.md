# 実装方針

## D1: scopeと工程配分
- 親T3/01・02の実contractを継承し、UI/client/dialog/実DOMへ限定。実HTTP APIはあるがVueの利用者操作はこの子で初めて受入する。上位T7/T8全体/CLI-TUI/desktop/他OS/正式性能は完了にしない。
- T4の正式committed外部smokeはtest、fresh finalとtask完了checkはreviewへ配分し、coding承認時はT4未checkを許す。見た目/docs/tests-onlyはcrossへ、重要3taskは独立taskcheck。親の統合test/reviewは省かず、子review後自動前進して続行する。

## D2: current typed transportの境界
- common Client.http のbounded streamed body/cancel settlement/実epochを使い、Agent専用のraw duplicate検査・strict target/snapshot・固定error codeを通す。送信は3UUIDだけ、input connection grantやPID/path/kind/stateを送らない。応答はversion1・5秒time形・status/agent/state/evidence整合・3UUID相関を検証する。
- App UIは既存current connectionに依存するが、HTTP自体へWebSocket grantを追加しない。cancelしても実fetch/reader.cancelのsettlement前にpromiseを完了扱いにしない。遅いfetchがabortを無視して値を返してもAgent transportで採用しない。
- test設定をvitest.config.tsと推測して読もうとしたが存在せず、既存pnpm/vite経路を使う。coding中のunplanned_lookupは1。tasks準備中のexact-json.ts推測はapps.appJSONが実アンカーと確認済みで、coding件数へ重複加算しない。

## D3: UIのopen所有と有限鮮度
- AgentClientがvisibleを一箇所で所有し、updateはcontext/phase/epoch/page変更でclose・失効するだけとする。Appが古いopen refを再送してcontext変更後に勝手に再openする経路を作らない。open/refreshのみintentを作り、旧promiseが残ればlatest intent1件を保持して実settlement後に進む。
- PJは明示metadataとしてcontextに含めるが、観測requestへは3UUIDだけを送る。run無し/状態未確認/既知の非稼働を区別し、存在しないrunを捏造せずIOしない。
- local request開始+5000msとserver expires_atの小さい方で鮮度を制限し、遅い応答・受信前の時計後退・期限切れをstaleにする。受信後の失効はrelative one-shot timerで、壁時計の後退に合わせて延期しない。期限timerはデータの失効だけで自動再送しない。server由来staleにも旧agentを混ぜない。時刻・状態の推定はcontrol/入力許可の根拠ではない。

## D4: raw publicationと既存private browser fixtureの再利用
- Appのphase/state/status hookと同期selected/page watchからAgentClientへ毎通知を渡し、VueがPJ/status ABAをまとめる前にcloseする。openはowner.visible一箇所で保持し、他modalの開始でもclose、managementOpenに含め既存PTY/input/resize境界を使う。
- browserではwork-inspection-harnessの既存private HOME/PATH/cwd/state/asset一致fixtureだけを再利用し、configuredWorkやwork APIは呼ばない。copyした/bin/catをprivate codexとして識別し、実モデルCLIは動かさない。単純な新modalのためframework追加は不要。
- serverのbuild.rs/main.rsという推測読取は不存在で、Cargo.tomlのbin soda.rsとruntime/assets.rsのinclude_bytesを実確認した。codingのunplanned_lookupは累計2（D2の1に今回1を追加）。

## D5: fresh final R1の期限切れfocus修正
- should1でcodingへ差し戻した。期限切れ時にsnapshotとtextareaを同時破棄していたため、result本文だけを空にし、textarea自体は常に同一DOMとして保持する。snapshot有りまたはstale時だけlabelを表示し、初期loading/非稼働時は隠す。native Tabのusable判定に従う。
- local latchや古いsnapshotは保持しない。期限後は空のreadonly欄とstale理由を示し、そこを読んでいた利用者のfocus/Tab導線を保つ。既存refresh-focus試験に加え、本文focus/同一DOM/空内容/Tab/closeを実browserで検証する。修正前へこの差分だけ戻した実buildで同testが落ちることを確認する。

## D6: CSS artifactを含むcommitted buildの厳密検証
- SFC templateのscope hashはCSSにも及ぶ。4d9b5f7で生成CSSをstageし忘れ、外部77test自体はpassでもtracked clean falseを検出したためtestからcodingへ差し戻した。生成CSSを含め直し、JS/CSS両方の実served bytesをfixtureで照合する。
- 外部helperはclean falseもexit1にし、scope表記を実計数13browserへ直す。前回の実測metadata/logを別保存し、失敗を成功で上書きしない。外部worktreeの自分の生成CSSだけをgit showのcommitted bytesへ戻し、新commitを試験する。product logicの追加変更ではなくT4 artifact/test-only修正としてcross R2とfinal再reviewへ渡す。
