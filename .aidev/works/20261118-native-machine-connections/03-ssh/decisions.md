# 決定記録

## D1: 凍結したA側sliceをproducer順で8タスクに分解する
- 背景: 兄弟02-bridgeは正式外部552outcomes/独立再review/strictを完了。親T3のA側catalog/SSH/current所有を実装する段階になった。
- 決定: native保存、SSH child、A link、realm binding、profile manager、操作job、実起動終了、恒久smokeの順で直列実装する。rootが実装と一次照合、重要T1..T7はtaskcheck、T8はcross/fresh final。
- 理由 / 代替案: 親の分割とscopeは確定済みであり再設計/再分割やユーザー確認を要しない。共有するauth/storage/current linkは直列のproducer順で結線する。
- 影響: T8のcommitted外部正式検証はtest工程で消化し、coding承認時は未チェックを許容する。04公開proxy/CLI/metadata購読、05Vue、親共同受入、上位残機能は継続して進める。この子の完了で全移行完了とはしない。

## D2: accepted catalog保存は有限ownerで実settlementとpublicationまで保持する
- 背景: T1はStateFiles/Flockと既存checked atomic IOを利用し、T6操作job/T7startupのproducerを作る。caller futureやsave observerの取消をactual IO終了と混同できない。
- 決定: Storeは実CallerGrant/Clientsとextra current intent checkを照合し、8個のowner permitとsingle writerで保存する。実FS結果をworker内に保管し、OperationPoolのactual effect/cleanup settlement後に既知Replacedを公開する。observerのdropやrename後logoutで巻き戻さない。unknown/unsafe diskはcurrent/admissionをsealし、root/lock破損はguard外でactual Clientsをfaultさせる。
- 理由 / 代替案: wait結果だけではcommit後の取消で実保存を失う。ownerのファイル参照をmonitor permitより先に破棄し、drainの受付閉鎖と実owner数を一つのguardで直列化する。missing fileだけは空native revisionをmemory上に生成し、最初の通常変更で保存する。旧形式default/修復readerは追加しない。
- 影響: T1はactual save/observer契約を後続へ供給する。中間machines moduleのdeadcode抑制はT7で削除する。通常11試験/14guardで検証し、正式外部と公開APIは後続。

## D3: 単一writer試験の制御mutexを実待機前に解放する
- 背景: guardのsingle-writerを外しても旧試験が通った。Rootが試験hookを直読し、実FSを止める間にhook mutexも保持して第二workerを偶然止めることを確認した。
- 決定: hookをtakeした直後にmutexを解放してからFS待機する。二番目のaccepted saveが第一FS待機中に完了しないことを実観測し、singlewriter guardを外してnamed FAILEDとなることを再確認した。
- 理由 / 代替案: 有効でない陰性を成功件数に数えず、試験側の隠れた排他を除く。製品のsingle writer以外が試験を通す構造を残さない。
- 影響: ineffective build/logはそのまま保持。最初10guardの復元SHAとhook修正後4guardの復元SHAを区別し、計14有効guardと復元後11通常試験で判定する。

## D4: actual caller拒否とatomicのCreateOnly衝突を区別する
- 背景: T1 taskcheck R1 must1。Rootがpersist/atomic.rsのRENAME_NOREPLACE/EEXIST分岐を確認し、同じConditionChangedでも実disk出現とgrant/intent拒否が別であることを認めた。
- 決定: workerが実grant/intentチェックで拒否した事実を結果と共に保管する。この場合だけnone/conflictとして既存currentを維持し、atomic側ConditionChangedを含む他の失敗はcatalog admission/currentをsealする。
- 理由 / 代替案: Errorの名前だけをcauseへ読み替えると、最終read後の外部ファイル出現をcaller取消と誤って扱う。実CreateOnly衝突をChecked pauseから作り、上書き無し/none/既存current非公開を確認した。
- 影響: 追加回帰1件＋旧分類/書き直したgrantとintentの各陰性3件をcompile/namedFAILED/exact復元。累計12通常試験/17有効guard、独立R2指摘0。過去陰性とSHA/無効試験の履歴は残す。
