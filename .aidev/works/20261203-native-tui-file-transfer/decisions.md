# 決定記録

## D1: 固定残件の通常TUIファイル転送を一つのfull/autonomous workで受け入れる

- 背景: 利用者は全Rust移行を確認不要の間自律継続し、利用単位で分割するよう指示している。T9.03.file-transferは未受入で、Web転送と画像clipboardは既にある。
- 決定: Linux通常TUIからlocal/登録SSH端末へ任意ファイルを送り同runで使う一連操作を対象にfull/autonomousで進める。既存の単独部品ごとにworkを増やさない。
- 理由 / 代替案: 新しい入力/転送/権限の境界があるためlightではない。GUI chooserを必須にせず端末内のパス指定を使い、外側端末の種類に依存しない操作を提供する。固定TSは外側端末へ委ねており、存在しないTSロジックを移植したとは扱わない。
- 影響: Rootが一次source照合・工程記録/Git/実行を所有。上流Sol medium、実装/検証/独立レビューTerra medium。各task commit/push、独立最終とstrict後に履歴保持のmain統合を行い次へ続ける。

## D2: 応答喪失を未適用と取り違えない表現を明示する

- 背景: requirements独立点検R1でAC5の「未適用扱いで自動再送しない」がAC2/AC4の結果不明と曖昧に重なると指摘された。
- 決定: 保存応答喪失は保存結果不明、貼付応答喪失は入力結果不明、どちらも未適用と見なさず再送しないと明記する。
- 理由 / 代替案: 原意と既存の所有境界を明瞭にする局所表現修正であり対象を変えない。
- 影響: 再点検後にrequirementsを承認する。

## D3: 手元の読み出しを一つの子プロセスに任せる

- 背景: 通常ファイルのopen・metadata・readは停止できないI/Oを含む。
- 決定: 同じsodaの内部入口を使い、検査済みFDと有限ブロックを子が所有する。TUIは取消後もwaitが完了するまで一つの子の枠を保持する。
- 理由 / 代替案: TUIと同じプロセス内のblocking taskまたはthreadを終了経路に置く案を退けた。利用者への期限と中断不能なI/Oの実回収を分ける。
- 影響: 通常TUI起動のownerをViewer交代より長く保ち、私有source子の限定dispatchとpipeを追加する。新しいserver APIや保管形式は追加しない。

## D4: 現在の端末WSと入力列で送信と復帰を扱う

- 背景: SSH転送専用の別接続では画面の監視する接続と転送のgrantが分かれる。
- 決定: 同じ物理WSの既存IDと有限の退役枠を使う。選択と確認だけをモーダルにし、転送中は見出しに進捗を出す。
- 理由 / 代替案: 別WSによる旧paint/scope失効の二重相関を避ける。通常キーを共通入力列で保留し、限定された取消chordで通常のEscやCtrl+Cと衝突させない。
- 影響: TabConnectionの新しいfile laneとInteractiveの予約を結線し、取消後も後着replyを物理WSの終了まで明示所有する。


## D5: 一回の入力予算と結果分類を既存Web転送に揃える

- 背景: design独立R1は、最大パス8件の引用/包みが8192bytesを超える場合のAC2との整合、確定失敗区分、両起動の検証明記の3件を指摘した。
- 決定: 既存Web同様、8192bytesに収まる完全な最長先頭パス列だけを一回貼り、残りは保存済み未貼付と理由を示す。一件も収まらなければパスなしとする。結果へ確定失敗を加え、通常両起動を明記する。
- 理由 / 代替案: 一回の入力上限を増やす/分割送信する/パス内部を切る案を採らず、現行入力所有と既存Webの意味を再利用する。requirements AC2に既存入力上限の扱いを局所明示する。
- 影響: 要件ID/利用単位は据置。requirements点検は既に2/2のためR3へ延長せず、この局所明示をdesign R2と後続全体reviewで確認する。designの3件を修正してR2へ渡す。


## D6: 入力予算外の保存パスと送出対象の状態を行ごとに区別する

- 背景: design点検R2は、入力上限により同じ束で貼付/未貼付が混在する結果の表現should1と概要の表現nit1を指摘した。
- 決定: 保存確認済みの各行へ貼付済み/未貼付/入力結果不明を記録する。送出対象の先頭列を固定し、ACK喪失ではその列だけを入力結果不明とする。概要も最長先頭列へ揃える。
- 理由 / 代替案: 束全体の状態一つだけで、確実な未貼付と結果不明を混同しない。入力の分割/再送は追加しない。
- 影響: rootが局所修正を確認。design点検は2/2のためR3へ延長せずarchitectureの契約と最終全体レビューに引き継ぐ。D5のrequirements/research再承認はCLIで後ろからunapprove/start/approveし、記録を維持した。


## D7: すべてのsource終了と画面を開く前の入力完了条件を明記する

- 背景: architecture点検R1は、正常/検査失敗/確認からの編集復帰でsource束の退役時点が不足するmust1と、前入力が完全に空になる条件の曖昧さshould1を指摘した。
- 決定: source正常終端・失敗・確認から一覧へ戻る場合もretireし、pipe閉鎖/kill/実waitで一枠を回収する。編集復帰はpath草稿だけ保持し再検査する。開く前は先行入力全件を送出し、未応答0/列完全emptyを要求する。
- 理由 / 代替案: 取消時だけのcleanupでは次回検査へ進めず、単なる空き容量判定では既存pauseのbegin_switchで入力を落とす。
- 影響: 正常経路も異常経路と同じ所有cleanupへ揃え、architecture R2で点検する。


## D8: Sourceの回収と転送束の失効を区別する

- 背景: architecture点検R2は、正常source終端時の「束退役」が未受領の保存/commit応答まで無効にし得るmust1を指摘した。
- 決定: source_retireは読取子/pipe/FDの回収だけとし、正常転送束とWS相関は保存応答/貼付応答と結果確定まで維持する。取消/選択失効時の転送終了は別の操作としてsource_retireを呼ぶ。
- 理由 / 代替案: 同じ束IDを持ってもsourceと通信の寿命は一致しない。正常読取完了を転送失効にしない。
- 影響: rootが局所修正を確認し、architecture点検2/2からR3へ延長せずtasksと最終全体reviewに明示して引き継ぐ。


## D9: Capability追加に伴う既存試験の構造体リテラルを同じT1で更新する

- 背景: RemoteCapabilities.dropped_fileを加えると、connection/git.rsとview/tab/machine.rsの既存試験リテラルにも新しい欄が必要になるとT1作者が報告した。
- 決定: この二箇所の試験データの欄追加だけをT1に含める。無関係のGit/機器UI動作は変更しない。
- 理由 / 代替案: 同じ型の追加に必要な通常の追随で、別タスク/workへ分ける利用価値はない。T1の関連試験と点検で確認する。
- 影響: 主担当が既存の自律実装権限で承認した。作者の未計画探索申告は現時点でrustix API1回、HTTP handlerの正確なheaders/status照合1回。F6で既に指定したVue参照は追加計上しない。最終申告で合計を確定する。


## D10: T2で必要なテスト構築と一生涯source回収の追随を同じタスクへ含める

- 背景: T2で既存private PendingInput/remote条件の実試験と、run_targetでの確実なsource終了が必要になった。
- 決定: connection.rsのcfg(test) PendingInput生成、tab.rsのcfg(test) remote指定、ownership_tests.rsのfixture追随とfile_source.rs::retire_currentをT2へ含める。
- 理由 / 代替案: 製品公開APIや別の転送基盤を増やさず、実処理/ACK/WSと通常TUI起動全体の所有を確認するための局所変更。
- 影響: 追加箇所もT2試験・点検対象とした。作者の未計画探索最終申告T2は3件、T1の4件と合わせて7件。rootの一次照合は二重加算しない。T2点検2/2済みのためT3で見つかる追加修正はcross/最終全体reviewへ明示しR3へ延長しない。

## D11: 実TTYで検出したReturning停止をT2の復帰境界で修正する

- 背景: 通常pairの2ファイル送信がPreparingのまま20秒で停止した。
- 決定: ACK済み復帰frameの証拠公開と、queuedイベント解消後の再描画をT2差分へ含める。cfg(test)のsource slotは子processを起動せずrecheck要求受理を検証する。
- 理由 / 代替案: 試験の待機時間や期待を緩めず、実際の停止原因を修正する。
- 影響: T2作者未計画調査の追加0。T2のtaskcheck2/2を超えてR3は行わずcross/新規最終reviewで全体点検する。T3のSSH/取消等は未完了のまま継続。

## D12: 取消からの再表示と容量時の描画負荷をT2でまとめて直す

- 背景: 実TTYで検査取消後の再表示が拒否され、別の容量診断で同じ画面の再描画が数秒で2MiBを超えた。
- 決定: 可視でACK済みの現在ownerへ復帰証拠を公開し、先行eventで延期した場合だけ元owner付き保留を追跡する。ファイル進行で実表示が変わらなければ全体描画を省き、SSH file replyは真正metadataとは異なる内部TabEventとして扱う。
- 理由 / 代替案: 操作の押し直しや試験記録上限の緩和で隠さず、同じ利用経路の正しさと軽量性を直す。
- 影響: connection/tab.rsと必要なmatch/実WS試験追随も同T2に含める。wire/サーバーAPIは不変更、追加差分をcross/新規最終レビューで点検し、T2のR3は追加しない。

## D13: 既存の最大4件のSSH転送枠を実際の送信にも使う

- 背景: 直列chunk/ACK後のsource readは、実SSH256MiBで20秒内に完了しなかった。
- 決定: 既存wire/laneの最大4を使い、全ACK後のcommitを維持する。sourceは一件ずつ進め、送信済みpayloadを保持しない。
- 理由 / 代替案: 期限や上限を広げず、同じ利用機能内で往復待ちを減らす。
- 影響: 実socket相関試験とT3同一容量試験を再実行し、cross/最終reviewで有界性・取消・late ACKを再点検する。作者追加調査0。

## デバッグ D1: test_defect / retry（coding round 1・2026-12-04T01:50:07Z）
- 根本原因: 容量不達はParamiko対向のTCP_NODELAY未設定と重いWS全量デコード観測の干渉。同じ通常pairと試験は対向設定をOpenSSH 9.6p1実装に揃え重い観測を外すとSSH256MiBが16.919秒で成功する。別に期限・transport復帰時の結果表示消失と期限のTransport/Unauthorizedへの混同がある。
- 修正方針: 新しい実装contextでT3対向TCP設定を根拠付きに固定し正式容量試験に重い観測を載せない。T2は期限と実run/auth失効を区別し、旧job・送信権限・旧保留入力を失効させつつ表示専用結果だけを通常復帰後まで保持する。commit喪失は保存結果不明、paste ACK喪失は送出先頭行だけ入力結果不明とする。部分WS送信の恐れがある期限では旧socketを再利用しない。
- 確認方法: 通常固定pairでlocal/SSH256MiB/+1拒否、deadline・run/owner交代・commit応答喪失・pasteACK喪失の実TTYを確認。結果可視/自動再送なし/旧入力隔離と同じ有効runでの入力再開を検証。期限20秒・容量・credit上限は維持。
- 確度: high
- 次の行動: retry

## D14: 接続復帰には表示用結果だけを保持し、取消送信失敗も同じ失効境界で閉じる

- 背景: Debug D1で再生成したViewerが転送結果を失うことを確認した。rootの追読で、通常の機器切替中にWS cancelが失敗した場合も結果退避前に戻る経路を確認した。
- 決定: paths/行ごとの保存・貼付結果と見出しだけをSignalsへ保持し、旧source・file lane・入力と予約は失効させる。commit応答喪失とpaste応答喪失を区別し、期限を先行判定する。部分WS送信の可能性がある旧socketは使い直さない。取消失敗は既存sealで閉じてから元のTransportを返す。終了時も元の終了コードを維持したFile報告をTTY復元後に出す。
- 理由 / 代替案: 結果の保持に旧送信権限を持ち越す必要はない。完了済み転送後の通常入力まで捨てると、通常入力の不明状態を隠すため、現にfile jobが所有する入力だけを破棄する。
- 影響: fresh Terra retryの追加探索はsoda.rs終了コード判定の1件、aggregate9。追加修正にも回帰の負対照と保存済み同一正例を用いる。T2のtaskcheck2/2を超えず、crossと新規独立最終reviewに全差分を渡す。T3/台帳の受入は実経路と正式入口の完了後。

## D15: 非選択ペインの最後のACK後も、選択ペインの最新描画証拠を回復する

- 背景: 静止した2ペインで通常入力Rは届くのにprefix+fが無通知で停止した。非選択ペインのFrameも全体のwitnessを無効にするが、非選択ペインACK後には再発行しない経路があった。
- 決定: 任意ペインのACK後、既存のactive最新paint/ACK・全projection/queued検査を通して証拠を再判定する。通知や返信がqueueに入り発行を見送る場合も、既存のowner付きrestore_witness_pendingで安全な再描画まで所有する。選択交代・不可視では失効させる。
- 理由 / 代替案: 通常入力が届くことはファイル画面用の証拠成立を保証しない。試験のresizeや追加出力で回復を誘発して停止を隠さない。guardを緩めず、既存の復帰機構を利用する。
- 影響: connection/tab.rs cfg(test)複数target fixtureを実WS試験に追加する（公開API/製品wire不変）。追加探索1、aggregate10見込み。T2点検R3は追加せずcross/fresh finalへ全差分を渡す。旧通常v6の実入口失敗と修正後の同一操作・保存pair検証を記録する。

## D16: 転送中のペイン交代で失効した旧入力を戻さず、新しい所有者の入力を再開する

- 背景: 通常v7で初期2ペイン入口は解消したが、転送中の選択交代後に通常キーが届かない。focus_nextの描画後にfile owner失効がbegin_switchし、入力modeを空にしたまま再開の機会を失う経路を直読した。
- 決定: 旧job/保留の一度の失効と、新ownerの最新描画/ACK後の入力再開を既存restore_witness_pendingへつなぐ。file_release_pendingのowner不一致も確認する。根拠の検査を緩めない。
- 理由 / 代替案: 古い保留を捨てるだけでは利用操作が完結しない。継続入力を促す追加出力やresizeで不具合を隠さない。通常入力の結果不明保護は維持する。
- 影響: 同じ現在T3で必要な製品修正と試験追補を、Rust3ファイルとscripts/docsの非重複対象に分け並行編集する。双方STOPまでrootの整形/build/runtimeを行わず、scopeが重なるなら直列へ戻す。承認/metrics/tasks/Gitはrootのみ。新workや微細taskへ分割しない。T2 taskcheck R3は追加せずcross/fresh finalへ渡す。switch試験も新paneのsetup時receiptを固定し、漏れをbaselineへ吸収しないよう強化する。

## D17: 手動切替の未応答入力バリアを保ち、実owner失効の応答退役と区別する

- 背景: ack_switch試験はACK未確定中に手動Cycleが完了することを要求していたが、既存の通常TUIはreply確定まで選択intentを保留する。旧v7の23.516秒の失敗はこの正常バリアに反したfixtureであり回帰負対照には採用しない。
- 決定: ACKを保留した手動切替は、旧queueを捨て未確定中は新対象へ送らず、ACK解放後に新対象へのfresh入力を検証する。ACK喪失と保留選択ではunknown報告・TTY復元・再送ゼロを別分岐で検証する。ownerが外部run/scope等で実際に交代した場合の旧ACKはseal/旧socket破棄へ送る。
- 理由 / 代替案: ファイル専用試験のために通常入力の結果不明保護を緩めない。未確定のreplyを新ownerへ継承せず、同時に有効な既知ACKの通常復帰も維持する。
- 影響: Rust350試験/owner復帰のsource負対照は成立済み。T3はscripts-onlyでACK制御の正常ケースと喪失ケースを分け、budgetの既存8件caseで実bracketed包み込みも確認する。新work/taskや不要な新TUI起動crossproductは作らない。

## D18: 保持した詳細結果を元の所有者に束縛する

- 背景: cross R1でD14の表示専用結果に所有者情報がなく、別pane/runの選択画面から旧結果を開ける不整合を確認した。
- 決定: DisplayResultへ元Ownerを保持し、Ctrl+Rの件数・詳細の両方を既存same_target（realm・物理接続epoch・scope・pane/run、bufferは対象外）で制限する。見出しとTTY復元後の終了報告の保持は変更しない。
- 理由 / 代替案: 結果の消去では失効時の状態報告を失う。旧送信権限を持たない表示データを残しつつ、異なる宛先の結果として表示しない。
- 影響: T2の局所修正と既存実WS/PTY試験の拡張、guardだけを外す負対照、通常pairの再buildと正式スモーク、cross R2と新しい独立最終で確認する。
