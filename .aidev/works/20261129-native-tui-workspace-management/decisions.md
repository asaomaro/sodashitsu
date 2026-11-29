# 判断記録

## D1: 作成から終了・元の作業への復帰までを一つの work にする

親の残件 T9.02.workspace-management を継続する。利用単位の一連操作として full/autonomous とし、server/CLI/TUI を小さい work に分断しない。実装 task は状態更新、画面と入力、隔離した通常起動の3責務を基本にする。既存 tab-management の strict 結果・証明・入力所有を参照し、型や所有処理を安易に複製しない。通常保存は機能として保持し、移行/互換コードは作らない。

## D2: 要件の受入追跡を補う

requirements 独立 R1 の should 3 件を反映。AC3 に最後の終了時の自動生成禁止、AC5 に受付後の取消/切断でも処理を失わない結果の確認、AC-I2 に全配下のタブ数・端末数の明示を加えた。新しい機能範囲や実装方式は増やしていない。

## D3: 更新送信前と送信後を分ける

design 独立R1のmust1/should2を反映。submitted前は古い対象で取消、submitted後は自分の更新通知で旧構成が変わっても応答と最新状態の照合へ進む。世代変更の遅延応答は表示へ採用せず結果不明を案内する。app保護拒否を409 target_changedへ固定し、UUIDの照合元をinspect応答でなく要求TabFocusへ修正した。rootも復帰先を安全に確立できない場合のUUID案内付き退出を明確にし、架空の選択画面への復帰を仮定しない。

### design 点検の遅着指摘の計数

主担当が点検者の中間メッセージ3件を最終結果と早く扱い、R1 report 3 と R2 start の後に、R1の追加should1件が届いた。追加は既に行ったfallback明確化で対応。CLIで既存履歴を書き換えず、R2のreportに遅着受領1件を合算し、工程通算4件を記録する。実際の独立R1はmust1/should3、R2の新規指摘は別記する。以後は件数を確定したFINALを待ってreportする。

### design R2 の最終結果と限定修正

R2のFINALはshould2件。主担当の置換が、点検直前に確定した「終了差分」の表現に一致せず、app保護のHTTP分類が未修正だった。置換件数をassertし409 target_changedを明記した。fallbackはrun交代だけでなくpane消失・layout不一致・元workspace/tab消失を含む証明不能時すべてにUUID案内付き退出を明記した。R2 reportは新規受領2件と遅着R1の1件を合計3件とし、工程通算6件（実際R1=4/R2=2）。doccheck上限2回のため追加ラウンドは作らず、主担当が限定差分とerror/fallbackの整合を直読した。T1/T2 taskcheckと最終独立reviewでもこの契約を点検する。

## D4: architecture の入力停止と表示メタデータの境界

architecture独立R1 should3件を反映。inspect前の入力停止と証明不成立時の安全退出をシーケンス図へ加え、通常名はT1保存公開→既存state_read/state_changed→T2接続metadata→MetadataChangedの経路、inspect labelは確認専用と明確にした。新しいWSイベントや常駐監視を追加しない。

## D5: タスクの故障注入と観測を具体化

tasks R1 should3件を反映。T1は既存保存ゲートentered後の実HTTP切断、T3は実upstream200後の応答遮断を担当し、段階の実測を混同しない。入力はT2決定論的試験とT3の実ACK/PTY受領を区別し、外部worktree smokeはT3分岐コミット後と明記。主担当は併せて既存domainテストとモジュール登録・共通HTTP失敗処理の対象ファイルを具体化した。

## D6: 結合fixtureの観測段階を既存hookへ合わせる

主担当がLocalTap/ResponseGate/ConfirmationGateと保存ゲートの実装を直読した。inspectとaddは同じHTTPパスなので、作成確認画面の完成後にResponseGateを設定し、Enter後のupstream200を捕捉する。入力遮断は既存hold_confirmationでpane_confirm送信前を止め、子ACK未成立を観測する。これはACKそのものの保留ではないためtasksの表現を具体化した。機能・タスク・ACの追加はない。実装準備の局所メモは.git/aidev-notification-fixtures/workspace-management-primary/fixture-preparation.md。

## D7: T1の検証範囲とwork全体への引継ぎ

T1の初期凍結候補で関連23件と独立taskcheck0を確認した。全workspaceのapp保護はCloseWorkspace→plan_editのprotected差分検査を直読し、実privateのapp所有ケースを試験済みとは呼ばない。新workspace経路の停止run/起動拒否/物理停止後失敗は未観測としてtest-resultへ残し、T2/T3と最終reviewで検証・一次読解・残制限のどれで扱ったかを確定する。新ガードの実負対照は全taskのソース固定後に行う。T1の完了はワークフロー内の実装単位であり、workspace-managementの正式受入を進捗へ加算するものではない。

## D8: test-only補強は最終凍結にまとめる

T1完了後に主担当がapp保護/停止runと実PIDの試験を補強した。TUIの編集と別ファイルなので準備を進め、コンパイルは全ソースが停止してからまとめる。変更済みソースから初期保存binaryを作ったとは扱わず、v1凍結/実行結果を保存したまま、新しい凍結と追加実行を記録する。

## D9: 長い名称でも終了対象のUUIDを見える位置へ置く

T2の主担当確認で、確認画面の名称を先に描くと長い同名接頭辞がUUIDを画面幅の外へ押し出すことを確認した。workspace確認行は短いUUIDを先頭にしてから名称を描く。長いUTF-8名称でも対象のUUIDを確認できることを既存の画面試験へ追加した。旧タブの画面配置は変更しない。

## D10: 同一タブの再表示では既存tabの復帰証明を保持する

rootの呼出し元確認で、workspace改名や読取り失敗からの同じtabの再表示もdisplay_tabを通り、既存tab_returnが無条件に消えることを見つけた。別tabへ移動したわけではないため保持し、異なるscopeへの表示と明示移動では破棄する。元tabのrun交代時に復帰証明による拒否を迂回し得る点を、実Viewerに新接続を渡す試験で確認する。機器切替はnew_viewerで証明を破棄する既存境界を維持する。この限定修正と追加試験はTerraが準備し、rootが実行・実負対照・独立T2R2を行う。
