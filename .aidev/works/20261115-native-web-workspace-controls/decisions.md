# 判断記録

## D1: 親T6をUI sliceとして継続
fbcc166で構造backendをlocal deliverし、Webの操作導線へ進む。current単一selected描画のままtab/pane整理を実用化し、空間同時描画/ratio/zoomは別leaf。手動tab/native dialog/明示buttonを採用し、dragや新store/依存を追加しない。一次UI規範と既存clientはrootが照合した。

## D2: 上流点検のfocus規則を統一
requirements R1ゼロ。design R1 must1はadd/split成功後focusの条件不一致で、同revision/readyの場合に限ると補正しR2ゼロ。architecture R1 must1は失敗時dialog内部focus/閉鎖後別focus維持の不足で、開閉・selectionRevision・focus移動を条件へ加えR2ゼロ。後者の規則はdesignにも反映。限度を増やさずtask/cross/finalで実装を点検する。

## D3: task分割とlocal着地
3task直列。T1/T2は重要taskcheck、test/docのみT3はcross。ユーザーのautonomous/各task local commit/最後のみpush/leaf後継続を適用。charterなし。formal性能/3OS/全T6受入はまだ行わない。

## D4: T1のcurrent通信
workspace操作の応答parserとClient.editを追加。単発POST/8KiB事前budget/epoch失効/true marker/ID衝突を確認。構造formの400をinvalid_inputとして可読化するため既存http写像へ400を追加。72unit/typecheck、重要taskcheck R1ゼロ。task文書R1 should1はbrowser pathの表記を統一しR2ゼロ。


## D5: close後の初回paintと選択修復
基本browserは当初成功したが、後継paneのpaintを先行させHTTP close replyだけを保留するとfocusが戻らなかった。明示user selectionと自動修復のrevisionを分け、accepted close完了後の後継focusを回復する。新pane完了/起動も後からのuser選択を奪わない。fix-only revert→Vue/Rust再buildでtoBeFocused失敗、App/compiled assets exact SHA復元→再build positive成功（close-focus-restoration.json、negative-close-focus.txt、positive-close-focus-restored.txt）。

## D6: 並べ替えはRootとkeyed DOM両方のfocusを保持
押したmoveボタンはpending/端到達で無効になるため、成功後は選択tabへfocusを戻す。最初のopener復帰案とtab復帰だけの案では、HTTPの後にWS stateが届くとkeyed buttonのDOM移動でbodyへfocusが落ちた。隔離browserのfocusin記録でtabに一度focusした後bodyへ落ちる実態を確認。WorkspaceTabsのbeforeUpdate/updatedで、直前に内部でfocusされていた同じ現存nodeを、bodyへ落ちた場合だけ復帰する。ユーザーが別要素へ移っていれば復帰しない。Root復帰だけ外す/DOM保持だけ外す二つのfix-only負対照を別々にVue/Rust再buildし同じmove後focus assertionで失敗。両source/assets exact SHA復元→再build→positive成功（reorder-focus-restoration.json）。前二案の失敗/一時診断ログも生のまま保管し、診断コードは削除した。

## D7: T2点検の消失した成功対象を修復
T2 R1 must1を記録してから修正。HTTP replyよりstate通知が先でも後でも、未知の新IDを古い一覧だけで拒否せずstatusを確認する。status404なら、同じ選択要求がまだ最新の場合に限り残存する直前pane/先頭pane/nullへ修復する（再試行は1候補まで、さらに404ならnullへ）。user選択へ古いerrorで割り込まない。別clientがcreated tabを削除してから保留replyを解放する実browserを追加。修復だけ外す負対照で空選択を再現し、source/assets exact SHA復元→再build positive成功。

## D8: 成功replyも閉鎖後の別focusを奪わない
pending dialogを閉じた後、tab focusだけをHomeで移し選択は確定しなかった場合も、遅いadd成功で新paneへ飛ばさない。dialogが開いたまま、または閉鎖後に別focusへ動いていない場合だけ新paneを適用する。選択適用待ちの別focusでもautoFocus/最終focusを抑止。手動tab focus→reply解放の実browserを追加し、このattention条件だけを外す別の負対照でも失敗→exact復元→positiveを確認（created-restoration.json）。D7/D8で2新case成功。copyや履歴の既存keyboard試験は操作欄による行高/Tab順変化へ追随し、固定KEY_HISTORY_40をDOMで前へscrollした比較に変えtarget成功。初回失敗rawはt2-browser.txtに残す。


## D9: 端末Tabを画面操作へ流用しない
T3のkeyboard試験でpane selectorから前側のmoveボタンへTabで一周しようとすると、途中で端末へ入りTabが端末入力になった。これは意図した製品境界。UI側へShift+Tabで戻る試験へ直し、端末からはCtrl+Shift+Mを使う。390pxでtab手動確定/下分割/rename/選択/順序/closeを実keyboardだけで通し、UIキーがPTYへ増えないことを確認する。

## D10: 開いたformでの非同期失敗後のfocus
新T3試験がmalformed成功replyの後にfocusがbodyへ落ちる実不具合を検出した。pendingで送信元button/inputを無効化するとfocusを失う。確定時の送信元をcaptureし、同じmodalが開いていて内部にfocusが無い場合だけ有効な送信元/適切な初期欄へ戻す。別focusが内部にあれば維持し、閉鎖済み/別modalには介入しない。fix-only revertのVue/Rust再buildで実browser失敗、source/assets exact SHA復元→再build positive成功（dialog-error-focus-restoration.json、対応patch/rawログ）。T2の2round上限は増やさず、この後続修正の独立再点検はcross/fresh finalへ渡す。初期失敗rawはt3-browser-initial.txt、試験だけのTab経路訂正とproductのform focus修正を区別する。

## D11: coding受入と外部smokeへ
全72unitと全16browser（skip0）成功、compiled asset照合、workspace all-target check/fmt成功。390px screenshotをrootが目視し、横overflowなし/全操作/端末出力を確認。cross R1ゼロ、form error修正の再点検を含む。T3では予定したtest/docに加えD10の4行のproduct修正が必要になったが、taskcheck上限を迂回する新taskは作らずcross/finalで確認する。新UIは既存--webが全16caseを実起動するためsmoke入口は17のまま。各task local commit、親T6は未完了、途中pushなし。
