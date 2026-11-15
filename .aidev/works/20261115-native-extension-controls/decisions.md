# 判断記録

## D1: 実行基盤の次に最小の管理・承認導線を接続する
- 背景: 前leaf native-extension-runtimeを669c513でdeliver。親T7は承認/設定/配布/業務サービスを残して未完了。
- 決定: full/autonomousで、既存controllerの有効状態とproject判断を実在する画面接続/最小Vue導線へ接続する。登録編集と配布・業務サービスは後続leafへ残す。
- 理由・代替案: 先に固定trueの画面権限でAPIだけを解放する案は採らない。現在の認証付き接続を調査し、明示確認と結果表示を持つ操作を先に作る。
- 影響: 親T7やT13の未完了scopeを縮小しない。実ユーザーstate/稼働環境を触らず、各task local commitと最後のまとめpushを維持する。leaf完了後も次へ進む。

## D2: 実native画面接続と同sessionのgrantを用いる
- 背景: research F1/F2より、既存native WSのUUID leaseとsession verifierをHTTPのConnectionGrantへ結び付けられる。
- 決定: 永続変更は実grantをdequeue直前にも確認し、coreへ渡すscreen IDはgrantから取得する。PortsはClients registryのlive/未cancel/Runningを調べる。自己申告の定数やis_screen=trueを使わない。
- 理由・代替案: 新しい偽sessionを作らず、既存のnative画面capabilityと同じ境界を使う。これは完全なユーザー資格情報や同一OS userへのhuman認証/OS sandboxではない。拡張のNDJSON権限だけでは画面管理操作を提供しない。
- 影響: 別session/架空/閉じた接続を拒否する。今後のnative TUIも同じ画面capabilityに接続できる。UIでの明示確認を併せて提供する。

## D3: caller既知のoperation UUIDで受理と結果を結ぶ
- 背景: core WriteTicket IDだけを応答すると、応答が失われたcallerはそのIDを知らずに結果を照会できない。core tracker自体は既に取消耐性を持つ（research F4/F5/F7）。
- 決定: 画面が毎回新規UUIDのoperation_idを生成し、key/digest/changeと一緒に送る。Hostがqueue slotと32件journal枠を確保してから受理し、queued/rejected/実ticketをsession verifierと結び付ける。同じIDの二重送信は409、照会は読取のみ。terminal結果は5分、進行中は削除せず、過去terminalを先にevictする。
- 理由・代替案: 通信断を取消成功と推測しない。callerのmutating requestを自動再送しない。server生成ticketだけ/永続的な無制限履歴は採らない。
- 影響: HTTP受理前Busyと、受理後controller Busy等のrejectionを区別する。結果記録はsecretを保存せずverifierを使う。期限/evict後404を失敗や未実行と扱わず、一覧の保存済み状態を確認する。

## D4: metadataの整合と管理読取の明示上限
- 背景: research F6/F8。別snapshotをjoinすると候補の整合を失い、既存64KiB readerは最大片logを読めない。
- 決定: coreの一つのstate lockから得るmetadata/candidateを追加し、全entry本文は選択した1件だけ返す。画面のHTTPは既定64KiBを維持し、管理一覧/logに2MiB、候補に128KiB、操作結果に16KiBの明示上限を設ける。一覧のroot全文は詳細候補で確認し繰返し送らない。
- 理由・代替案: 全通信の上限を一律に引き上げたり、全登録本文を毎回送信しない。current config16件/root32の既存上限と200×4096bytesのlogから、有限の観測上限を選ぶ。
- 影響: malformed/oversize応答は管理画面で診断し、表示した内容とdigestを確認対象として捕捉する。実metadata最大件数/JSON escapingも検証する。

## D5: 追加observerを作らず既存trackerの完了時刻を使う
- 背景: design doccheck R1 should指摘。core write1件の制限では、前observer終了前に次writeが始まる過渡期のobserver1件を保証できない。root点検でも同じ過渡期を確認した。
- 決定: coreの既存trackerが最終結果publish直前に単調Instantのcompleted_atを設定し、WriteTicket cloneから参照する。journalは既存progressと時刻を読み、observer taskを追加しない。
- 理由・代替案: observer用permitを別途設けるより、完了を既に所有するtrackerから確定時刻を得る方がtask/所有が少ない。trackerのcancel/settlement待機は変更しない。
- 影響: core actions.rsのticket metadataも重要taskの点検対象。保持期間は実完了後5分、journalの読取間隔で不正に延びない。

## D6: 重複拒否は有界の結果保持期間内だけと明記
- 背景: design doccheck R1 should指摘。record削除後にも永久に同IDを拒否することは、有界のmemory journalでは保証できない。
- 決定: 重複拒否はrecord保持中だけ。UIは新しい明示intentごとに新規UUIDを作り、期限/evict/再起動後の404を未実行と推測して古い更新を再送しない。結果不明は現在の保存済み状態を確認して、新しい明示確認だけで次の操作を開始する。
- 理由・代替案: 永久tombstoneや移行用保存を本体へ増やさず、通信断からの自動replayを防ぐ。
- 影響: API/UI文書と境界試験にretention内重複、evict/再起動後の不明、ID非再利用を含める。

## D7: 有効切替のdigestもcoreの同じlockで確認する
- 背景: researchでset_enabledの既存入口はkeyだけを検査する。Hostでcandidateを読んでから別lockでset_enabledすると、その間のmaintenance更新を原子的には防げない。
- 決定: current Rust APIのset_enabledへexpected Digestを必須追加し、desired検索とdigest検査を同じstate lock内で行う。旧signature/aliasは残さず、使用箇所5call（controller_smokeとcontroller_runtime tests）を更新する。
- 理由・代替案: Hostの先行検査だけに依存しない。decideは既に同じlockでdigest一致を確認する。revokeはcurrent root/idから権限を減らす操作で、bodyのrootを受け付けない。
- 影響: core actionsの重要taskcheckへ含める。手動user設定の将来変更まで凍結する保証ではなく、現在catalogに対する受理時点の検査である。

## D8: dialog全体のcloseと内部stageの戻り先を分ける
- 背景: architecture doccheck R1 should1。非表示になったdialog内を全体close後のfallback focusにはできない。
- 決定: 内部stageの対象消滅は表示中の管理タイトル等、全体closeはAppの元入口/表示中の代替入口、logoutは新login画面のfocusへ任せる。併せて結果の対象を取り違えないようOperationRecordに受理時digestも表示する。
- 理由・代替案: opener/stageの所有を区別し、非表示要素へfocusしない。keyが同じで登録内容が変わっても結果は受理時digestへ結び付ける。
- 影響: design/architectureのfocus記述を最小修正。現在の14 ACは維持し、実browserのtarget消滅/close/logout/late応答で検証する。

## D9: core呼出し直前の段階も不明として所有する
- 背景: T2のpanic/abort境界の実装点検。queuedのままcore actionを呼ぶと、ticket取得とjournal attachの間の異常を「未実行の拒否」と誤分類しかねない。
- 決定: core呼出し直前にStartingへ移し、通常はticketへattachする。guard異常終了はQueuedだけclosed rejection、Startingはeffect unknownのuncertain、既存ticketはそのままとする。write_id未取得のrunning/uncertainはnullを許す。既知のcore pre-write拒否だけnone/rejectedとする。
- 理由・代替案: 書込の可能性がある段階を取消・未実行と推測しない。追加taskや永続履歴は不要。
- 影響: journal unit/owner異常試験とtyped clientのnullable write_idに含める。core tracker/leaseの所有は不変。

## D10: 現在protocolのWS契約と空variantのstrict shapeを確認
- 背景: T2初回fixtureで必要なsoda.v1 subprotocolを省略し400となった。http.rs::websocket/topology.rs::connectを直読してfixtureを訂正。次にstrict入力試験が、serdeのtagged unit variantではunknown fieldを無視することを検出した。
- 決定: approve/deny/revokeを空struct variantへ変更しdeny_unknown_fieldsを実際に効かせる。wireは同じkind objectの現在形式のみ。実HTTPのunknown field回帰をfix-only負対照/実build/厳密復元で確認する。
- 理由・代替案: 不要fieldを無視する互換挙動や、試験の400条件緩和を作らない。subprotocolは製品を変えずfixtureが現在契約を使う。
- 影響: 初回compile/refactor輸入漏れ・WS失敗・shape失敗の原ログを保存。T2の予期しない一次再探索はWS契約の1箇所。

## D11: 再起動後の端末fixtureでも子プログラムの準備を待つ
- 背景: T2の全server試験と単独再試験で既存terminal_streamの再起動ケースが6秒timeout。新runの購読完了だけで入力し、Pythonのtty.setrawがその入力をflushする可能性があった。受入済み95bb45cの隔離worktreeでは同じ試験は通り、常時失敗ではない。
- 決定: 第二runでもRED出力を待つ。fixtureの既存hold-start gateで子の準備を遅らせ、待機行だけを除去した負対照が実build後にtimeout、厳密bytes/SHA復元後の正対照が成功することを確認した。製品の入力処理やtimeoutは変更しない。
- 理由・代替案: 購読はPTY接続を保証するが、子プログラムのraw modeを保証しない。待ち時間の引き上げや無根拠な再実行を採らない。
- 影響: T2対象にterminal_stream.rsのfixture補正を追加。初回負対照はrelease joinも除去していたため、joinをCOMPLETE後へ移し、RED待機だけを除去する厳密な負対照に改めて原ログを保存。予期しない探索はD10のWS契約に加え、実保存lockの種類と既存端末fixtureの計3箇所。

## D12: 保存中の競合を内部エラーにしない
- 背景: T2 taskcheck R1 should1。coreのreserve_write失敗はCheckError::WritePendingで、包括分岐によりinternalへ落ちていた。
- 決定: WritePendingをBusyへ対応付け、既存の保留IO実HTTP試験に別operation_idの拒否分類を加えた。
- 理由・代替案: 正常な単一write制限を障害として扱わない。受理済み先行処理と追加要求の結果を混同しない。
- 影響: 原ログpending-write-negative/positive.txtに修正だけを戻した実build失敗と厳密復元後成功を保存。

## D13: current登録の文字数と有界値を一致させる
- 背景: T3 taskcheck R1 must1/should1。説明200文字・title80文字はUTF8 byte数ではなくUnicode scalar数で、サーバは最大4倍bytesを許す。args合計32768bytesと集合制約もcurrent登録値の一部。
- 決定: description/titleのscalar数とbyte数を両方検査し、args合計・NUL、allow/view集合の重複/空を検査する。表示に必要な全登録JSONは変更せず保持する。
- 理由・代替案: 正常な日本語や非BMP文字を拒否しない。独自緩和や互換aliasは不要。
- 影響: 追加3試験とfix-only負対照（実Vue build→3失敗→厳密bytes/SHA復元→build/成功）を保存。現在108 frontend tests成功。

## D14: native dialogのTab境界を明示する
- 背景: 実390px browser試験で、native showModalだけではTabの端からbrowser chromeへfocusが出てdocument.activeElementがdialog外となった。基本操作3件は成功していた。
- 決定: 表示中・有効なtab stopを取得し、Tab/Shift+Tabの端だけを循環させる。dialog自体にtabindexは置かず、見出しは初期focus用-1。他のキーは変更しない。
- 理由・代替案: APGのdialog内循環と背面PTY非漏洩を満たす。テストをbody許容へ弱めない。
- 影響: handlerの結線だけ除去する負対照でVue/Rust双方を再buildして実browser失敗、source bytes/SHA厳密復元・再build正対照成功を保存。未知結果を明示破棄するまで次の変更を無効にし、open/phaseの非同期継続はgenerationで旧read loopを起動させない。

## D15: 閉じる際の未送信intentとaccepted結果を分け、通常監視をmetadataだけにする
- 背景: T4 taskcheck R1 must1/should2。未送信確認のclose破棄・一覧focus・full JSON取得頻度がdesignと不一致だった。
- 決定: close時に確認と選択stageを破棄し、accepted operation ID/promiseは保持。backは元登録button、消滅時headingへ。catalogのdigest変更で確認/古い候補を無効にし、登録本文は選択/明示更新時だけ取得する。通常監視はdecision/disabled等metadataを更新する。
- 理由・代替案: 不要な定期JSON clone/転送を減らし、古い確認の復活や誤った対象へのfocusを防ぐ。body更新は利用者が明示確認する。
- 影響: 実browser3回帰と修正だけを戻した負対照/実build/厳密復元/正対照を保存。既存27+初期4browserは2.5分で31件成功済み、修正後は影響7browserのみを再検証し最終外部smokeで全体を再検証する。

## D16: 背景読取でfocusを失わせず、消える確定・結果buttonの戻り先を保つ
- 背景: T5の実browserで、定期readのloadingにより選択中の更新buttonをdisabledにして焦点を失い、登録削除後のfallbackが働かなかった。追加assertで、確定buttonがDOMから消えた直後にもdialog外のbodyへ焦点が落ちることを検出。
- 決定: 明示read更新buttonは背景loadingでは無効にせず、再選択は旧readを取消して直列loopを更新する。確定/結果破棄では削除された操作buttonの焦点だけを次tickに見出しへ戻す。新しいfocusやclose/世代変更の後では復元しない。
- 理由・代替案: Tab trapをbody許容へ弱めず、キーボード利用を継続する。背景観測の完了を待たせるためにfocusを捨てない。
- 影響: T5は製品focus修正とshared smoke config変更を含む重要taskとして独立taskcheck。既存31browserだけで150秒を要し、追加8件とbuildが180秒枠を超える見込みのため全smoke commandのdeadlineを240秒へ変更（各browserの30秒/期待8秒は不変更、追加smoke本数なし）。config SHAを更新して外部driverは厳密復元する。外部smokeはcommitted T5をtest工程で実行する。

## D17: 確認の取消は元の操作buttonへ戻す
- 背景: T5のキーボードのみの実browserで取消後がheadingへ戻り、元の有効/無効buttonへ戻らなかった（AC-I4）。
- 決定: 確認のactionから現在表示中の同じ操作buttonへ戻す。対象や操作buttonが消えた場合だけheadingへfallback。過去のDOM nodeを無理に復元しない。
- 理由・代替案: Enter/Space/Tab/Shift+Tab/Escapeで操作を継続でき、古いfocus intentで新しいfocusを奪わない。
- 影響: 実browser失敗、focus復元の該当選択分岐だけを戻したVue/Rust再buildの負対照失敗、厳密復元・再build正対照成功を保存。T5の予期しない探索は背景loadingと消える確定/結果buttonの2箇所（work累計5）。当初25files見込からfixture共有・既存端末fixture補正・dist/設定入口を含め約33product filesへ増えたが、新しい機能scopeは追加せず各重要taskを独立点検・local commitで分けた。以後の登録編集/package/serviceは別leafに残す。

## D18: test-resultの原ログを無改変で残す
- 背景: Playwright原出力の行末spaceをtest-resultのfenceへそのまま収録し、着地前diff checkが検出した。
- 決定: 既存workと同じく、このworkのtest-result.mdだけにwhitespace attributeを設定し、原ログは切り詰めない。
- 影響: 製品コード/試験結果は不変更。全体globの例外やsourceの警告抑制は追加しない。
