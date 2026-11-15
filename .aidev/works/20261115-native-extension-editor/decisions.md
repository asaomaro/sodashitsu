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

## D5: 失敗した入力をコピーできる1件の控えを保持する
- 背景: T2のUI結線で、送信時に全草稿を消すだけではbackendのcurrent validationが拒否した入力を直すための控えが失われる。
- 決定: Observedの最大1件に送信したraw（または削除した元Entry）を最大64KiBで保持し、結果regionのdetailsからコピー可能にする。新versionへ再bind/自動再送はしない。明示結果了承/readかauth失効で破棄する。
- 理由・代替案: 無制限の履歴や自動mergeは不要。送信時にsource/draft/confirmationを解放するため、保持全体はdesignの約212KiBのUI値予算を超えない（実PSS保証ではない）。
- 影響: 失敗時のコピーと結果了承をbrowserで検証し、旧format/新backend機能は足さない。

## D6: 通常restartの有効Cookieとブラウザ観測を正しく検証する
- 背景: T2 browser R1で新規6件中5件成功、実CRUD/restartの末尾だけlogin token欄待ちでtimeout。有効なCookieはportに依存せず通常restart後に自動認証できていた。失敗生出力を先に記録した。
- 決定: restart後は新URLへのgotoと実画面の接続済みを確認する。新しい認証入力を要求しない。keyboard試験のframe observerはlogin前に登録し、実state_readが捕捉されたことも前提assertにする。
- 理由・代替案: 製品を変更してfixtureの誤った再ログイン前提へ合わせない。遅れて登録したobserverで空bytes同士を比較する見落としを防ぐ。
- 影響: 製品変更なし。変更した2試験だけを再実行し、他4件はR1成功を保持する。正式testでは新規全数/既存全数を外部worktreeで確認する。

## D7: UI要素の削除/無効化によるfocus喪失を同じ条件で救済する
- 背景: T2実browser回帰で結果了承後のactiveElementがdialog外へ落ちるassert失敗。修正前の生出力/画像を保存した。
- 決定: readSourceで結果/草稿を外す・read buttonを無効化する場合、manual observeで照会buttonを無効化する場合、invalidateで確認buttonを外す場合を列挙し、操作元が利用不能になりfocusがbodyへ落ちた時だけgeneration/open付きでh2へ救済する。遅いHTTP結果そのものではfocusを動かさない。
- 理由・代替案: 全結果更新でfocusを移すと後のユーザー操作を奪う。要素が残る/現在focusが別にある場合は変更しない。既存textarea focus保持とclose/reopenの非奪取も回帰確認する。
- 影響: 1点保護を戻す実build負対照→厳密復元→再build/browser正対照を追加。T2重要taskcheckと全体crossへ含める。

## D8: 手動照会中のbuttonはaria-disabledと受付guardでfocusを保つ
- 背景: D7のreadSource正対照は成功したが、manual observeのdisabled buttonはblurがnextTickより後になり救済条件を外れる実browser失敗。R1失敗出力/env/画像を保持した。
- 決定: 手動結果照会と一覧の明示source read buttonはaria-disabledを使い、関数入口でloading/ready等を再検査して重複受付を防ぐ。native disabledによる遅いblurを起こさずfocusを維持する。DOMから外す結果/草稿や確認の救済はD7の限定条件を維持。
- 理由・代替案: setTimeoutでblurを追い掛けると遅いfocus奪取を増やす。guardで実行可否を所有し、見えているbuttonのfocusを残す。
- 影響: aria-disabled保護1点を戻す負対照とreadSource保護1点の負対照を別々に実buildで失敗確認し、exact復元/再build後の正対照を行う。

## D9: 追加browserと最終smokeの時間枠を有界にする
- 背景: 新editor16scenarioと既存40scenario、特に累計30回の実2秒pollは約1分を要する。既存40は2.9分。
- 決定: design通りsmokeTimeoutSecを240→420秒へ。新specは既存--webの恒久対象。独立target/committed外部worktreeの全18smokeで全56browserを一度検証する。T3追加3caseは保存先切替無送信/無mkdir、no-opのbytes/inode/mode維持、最大64KiB current文書と>64KiB read envelope。
- 理由・代替案: poll予算を短縮してtestへ合わせず、browserの実経過と単一worker/retry0を保つ。全Rust suiteをfrontend-only変更で意味なく再実行しない。
- 影響: 新config SHA256 b5e7f021b4c70087d3e737874b4979becd4f59af019ba0bfbc3c0453cb2ef6bdをexternal driverのfinallyでexact復元。T3はtest/docs/CSS見た目/configのみでcrossへ集約し、状態やAPIの追加変更はない。

## D10: 文書の追加アンカー確認を計上する
- 背景: T3の登録手順の更新時、既存host/runtime文書にも「Vue editor後続」という同機能の古い案内が残っていた。
- 決定: 当該2箇所も現在の登録画面案内へ更新する。追加の検索/照合をunplanned lookup1件として記録する。
- 理由・代替案: 登録編集本文だけ更新して別の同API案内を誤った状態で残さない。関連しない旧UI節の全改稿は後続の全体文書受入へ残す。
- 影響: codingのunplanned_lookupsは現在合計1。source調査はrootが実施。

## D11: T3を重要点検へ追加し、canonical→編集文字列のサイズ境界を直す
- 背景: cross R1 should1をreportして記録。backslashを多く含む有効な単一Entryはcanonical文書64KiBでもpretty表示が64KiBを超える。2Entryの境界試験だけでは検出できていなかった。
- 決定: 追加実browser回帰でまず失敗を確認し、prettyが入力上限を超える場合だけcompact canonical文字列を使う。編集と削除用控えの両consumerで同じ関数を使う。現在形式の表示上の整形であり、旧reader/互換処理ではない。
- 理由・代替案: 上限を緩めたりuserのrawを再生成せず、serverから読んだcanonical Entryを全項目保ったまま入力可能にする。元のJSON編集入力はexact rawのまま。
- 影響: D9時点のT3はtest/docsだけだったが、今回のproduct変更をT3重要taskcheckへ追加する（tasksの条件に従う）。crossはR2で修正結合だけを再点検。回数上限をresetしない。
