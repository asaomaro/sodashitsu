# 自律判断

## D1: T7の次sliceを登録編集Vueへ限定する
- 背景: 利用者はnative Rust化の全taskをaidevで自律継続し、taskごとlocal commit、最後に履歴を保ってpushする方針。backend登録編集は462b1e5でlocal deliverし、画面は未実装。
- 決定: full/autonomousのnative-extension-editorを起こす。要件・protocol/state・UIの振る舞いを変えるためlightでなくfull。現在の登録read/edit/resultへVueを接続し、package/servicesを同時に増やさない。
- 理由・代替案: 任意pathのファイルeditorや旧Node API adapterを足さず、current backendの認可・競合・結果所有をそのまま使う。大きな製品領域は数十files以内のleafへ分ける既方針に従う。
- 影響: 基点462b1e5、dependsOn native-extension-registration-edit。途中push/PRなし、各task検証/独立点検後local commit、local deliver後も次leafへ進む。native親T7全体は未完了のまま。

## D2: 独立dialogと生JSONの単一Entry編集を採る
- 背景: research F1–F7。current backendは既に全fieldを検証し、frontendの既存parseJSONは重複keyを保持しない。既存managerの責務は状態・承認。
- 決定: Appに「拡張の登録」入口を追加し、独立したnative dialogで明示read→入力例付き生JSON→完全確認→結果を扱う。入力は確認・送信までexact rawのまま。既存managerの承認導線は維持。新namespaceのstrict validator/clientを用意する。
- 理由・代替案: 全項目の専用formはviewsまで大きくなり、未知fieldを落とす危険がある。JSON editorなら現在の全項目を保持し、Rust/Node例で開始できる。JSON.parse後にstringifyする案は重複/overflowを黙って変えるため棄却。バックエンドの旧readerや管理用の新権限は不要。
- 影響: 保存前に生JSON・省略項目は現在defaultであること・user実行/project要承認・更新削除の停止を明示。観測は1つのknown intentだけ、閉じるとreadを止めても送信promise/IDは維持する。

## D3: 草稿と自動観測の寿命を確定する
- 背景: design独立点検R1 should2（poll総数上限と草稿再open未確定）。指摘2をreport後に修正した。
- 決定: 明示close/Escapeは未送信草稿を表示済みの説明に従って破棄。再接続/対象変更は草稿をコピー可能に残してsource/確認を無効化し、新versionへ自動再bindしない。再読取は明示の草稿破棄を経る。自動結果観測は1意図につき累計30回、再open等でもresetせず、超過/観測error後は手動1回照会だけ。
- 理由・代替案: 古い草稿に新しいversionを暗黙に付けると競合の意味を失う。自動照会を期限なしに続けず、knownIDを残す。
- 影響: clientのraw byte保持と同じくUIの状態寿命をT2の重要taskcheck/実browserで検証する。

## D4: UIの観測所有とAPIを小さく分離する
- 背景: source/versionとmutation/結果、close/generation/focusの寿命を同じ値で扱うと、遅いreplyや再openでaccepted意図を失う。
- 決定: pure registrations module、既存Client内API、独立Vue editor（最大1Observedとread所有）、Appの入力blockingへ分ける。新しいglobal store/worker/backend actorは作らない。表示と非同期観測の責務が跨るためarchitectureを実施する。
- 理由・代替案: 既存承認managerに登録編集を混在させる巨大state、旧namespaceのvalidator緩和を避ける。小〜中規模なのでsubtaskは作らずtaskごと段階commit。
- 影響: T1 pure wire/client、T2 editor/App/実browser、T3追加browser/docs/全体検証を想定。途中レビューや全体testを理由なく重複しない。
