# 判断

- D1: 利用者の継続済み指示とRust AGENTSによりfull/autonomous、ユーザー利用操作「Webから別タブへ端末を移す」を1workで進める。3taskを基本とし、API単位で別workに切らない。
- D2: TS dragの完全なUI再現は求めず、キーボードでも完了できる移動選択/確認を現行Vueに設ける。domain/ownerは既存Rust転用、旧互換や新しい汎用移動基盤を導入しない。
- D3: rootが一次資料照合・全実行・aidev・Git、Sol mediumが上流設計、Terra mediumが実装/検証準備/独立点検。変更領域試験一度＋commit済別WT正式smoke、fresh final。ユーザーの既存許可によりtask毎push、最後mainへno-ff merge/pushし次へ進む。

- D4: researchで通常WebからTUI専用routeに到達できないこと、原子的な元画面証明のread不足を確認した。通常HTTPへmoveのみ公開し、同じpane owner screen()を再利用したreadを加える。Rustのserde hashをJavaScriptで再発明しない。domain依存をprotocolへ追加しない。
- D5: design独立点検で同epochの不明結果もVerify可能と明記した。別epochで禁止するのはApplyであり、現接続でのread/Verifyは許す。責務の移動/新しいowner基盤はなく既存境界へのread追加なので独立architectureは挟まない。

- D6: rootの私有TMPDIRをrepo .git内に置くとGit rev-parseが親の.gitをbare repositoryとして検出し、既存非Git fixtureがworktree_unavailableになる。実read比較で.git内はexit0/false、/tmp私有dirはexit128/not a git repositoryを確認。製品コードを変えず、runner v2でHOME/tmp/XDGをrepo外の専用0700 /tmp配下へ移す。同じ修正済binaryで失敗した関連1件と未実行guard1件だけを再実行する。v1runner/logは保存する。
