# 判断

- D1: 利用者の継続済み指示とRust AGENTSによりfull/autonomous、ユーザー利用操作「Webから別タブへ端末を移す」を1workで進める。3taskを基本とし、API単位で別workに切らない。
- D2: TS dragの完全なUI再現は求めず、キーボードでも完了できる移動選択/確認を現行Vueに設ける。domain/ownerは既存Rust転用、旧互換や新しい汎用移動基盤を導入しない。
- D3: rootが一次資料照合・全実行・aidev・Git、Sol mediumが上流設計、Terra mediumが実装/検証準備/独立点検。変更領域試験一度＋commit済別WT正式smoke、fresh final。ユーザーの既存許可によりtask毎push、最後mainへno-ff merge/pushし次へ進む。

- D4: researchで通常WebからTUI専用routeに到達できないこと、原子的な元画面証明のread不足を確認した。通常HTTPへmoveのみ公開し、同じpane owner screen()を再利用したreadを加える。Rustのserde hashをJavaScriptで再発明しない。domain依存をprotocolへ追加しない。
- D5: design独立点検で同epochの不明結果もVerify可能と明記した。別epochで禁止するのはApplyであり、現接続でのread/Verifyは許す。責務の移動/新しいowner基盤はなく既存境界へのread追加なので独立architectureは挟まない。

- D6: rootの私有TMPDIRをrepo .git内に置くとGit rev-parseが親の.gitをbare repositoryとして検出し、既存非Git fixtureがworktree_unavailableになる。実read比較で.git内はexit0/false、/tmp私有dirはexit128/not a git repositoryを確認。製品コードを変えず、runner v2でHOME/tmp/XDGをrepo外の専用0700 /tmp配下へ移す。同じ修正済binaryで失敗した関連1件と未実行guard1件だけを再実行する。v1runner/logは保存する。

- D7: 正式browser R1の既存/新規タブは移動自体は確認済みだが、confirm buttonがsending時にunmountされfocus所有を失いdialogが残った。confirm/sending/restoringで同じDOMを保ち、aria-disabledと段階guardで再操作を防ぐ。既存の選択/接続/focusRevision/ownsFocus検査は緩めない。実RED2件を修正後の対象にし、失効/再接続の成功済みcaseはその境界を変えない限り重複実行しない。

- D8: restoringでのClose表示変更は、成功済みthirdcaseの中間メッセージ待ちにも影響する。最終status完全一致を明示し、この共通表示/照合境界を影響範囲としてthirdも再確認する。再実行はbrowser3caseのみ、成功済みRust4/Web184は不変更で再実行しない。cross R2とfix taskcheck R2は各0。

- D9: 最終R1 SHOULD1に対し確認段階のBack focus回帰を旧binaryでREDにした。preparing直前のdialog focus所有とfocus世代を記録し、confirm後nextTickで同じ開いたdialog・同stage世代・同focus世代・body/同dialog内であることを確認してBackへfocusする。close/unmount/別UI/新stageの遅いfocusを防ぐ。T2/crossのtaskcheck上限は変更せず、修正の独立再点検は実検証後の最終R2に絞る。

- D10: 最終R2追加0、191 uniqueと10ACを受け入れる。ユーザー継続許可によりtask/fixのlocal commitを逐次push済、PRは作らずstrict/台帳照合後mainへno-ff merge/push。部分利用操作なのでT13.03.other-controls全段階をacceptedにせず、固定重み/基準/定義/notes/statusを変えない。次は同tab内配置の現物と固定TSを照合する。
