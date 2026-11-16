# 決定記録

## D1: 凍結したVue consumerを直列8taskで実装し、全SDK/API結合の受入は親で閉じる
- 背景: 01core/02runtime/03rendererはreview済み。04は親design/architectureでcurrent client/表示面/設定dialog/focusとSDK例・手順を所有する。子の下に再分割しない。
- 決定: full/autonomousでT1〜T7をrootが直列実装・重要taskcheck・local commitする。T8はtest/review/cross/fresh final/外部起動確認だけの確認taskで、coding承認時に未チェックでよい（task_checksへ加算しない）。途中push/PR無し、確認不要なら親統合へ自動前進。
- 検証境界: Client純粋protocol/transport、DisplayClientの所有とDOM部品はstrictな現在DTO/非権限fixtureで単独確認する。部品を実browserへmountし03のnative配信固定page/portを使っても、契約mockの本文/設定をactual server認可・保存の受入と称しない。実Rust/Node SDK→nativeAPI/current real grant/content/frame.ready→served Vueの全結合・既存全browser/全smokeは親T5で一度実行する。T7でその実行可能な入口を用意する。
- 影響: current native schemaへ直接接続し、alias/旧reader/Node初回引継ぎ/固定screen許可を置かない。script capabilityは実consumerのengage/focus防御と標準source対応が揃ってから広告し、未結線時を成功で隠さない。

## D2: 接続と本文/描画/操作結果のownerを分け、既存PTYの順序を保つ
- 背景: 現Clientは一つのphysical WS/epoch、ordered receive、PTY ACK/input/visible/run所有を持ち、httpはbounded JSON専用。新display eventでordered receive内のHTTP/WS replyを待つとACK期限/応答を自己阻害する。
- 決定: Clientが現在WS/実connection header/HTTP transportを所有し、DisplayClientが現在subscription/visible target/finite fetch2/frame generationを所有する。metadata反映または現portへのhandoff後にだけ即ACK、本文fetch/ready RPC/作者実行はordered receive外へ渡す。各subscription置換/phase/版/たたみ/closeでbody/port/旧callbackを失効させる。
- 操作: known operation IDを送信前に生成し、完全intentはローカルで固定する。accepted/不明後は結果readだけ、再送しない。設定の累計30回×2秒pollはdialog close/reopen/connection変化でもresetせず、閉じてもownerを保持。手動read/不明表示を用意する。上限32で未完了結果を黙って捨てない。
- 影響: bodyはraw UTF8/2MiBとid/version/byte headersを検査し、global2はreaderの実消費/取消まで保持する。TerminalPaneのrun key/ref/resize/IME入力所有を替えない。script bridgeの自己申告は認可に使わず、実親DOMのfocusとユーザーgestureを観測する。

## D3: 現在wireと操作結果を別のstrict consumer型として定義する
- 背景: 02のmetadata/epoch/subscriptionはUUID、data_jsonだけがnative exact integer文字列。settingsの実完了はuncertainでもerror/effect/cleanup/preferences結果を持ち、旧extension管理recordと異なる。
- 決定: new displays.tsに現在DTO/strict parser/target/intent→REST bodyを定義し、frame action parserの8KiB string fieldsを再利用する。mainの数値型を緩めずdata_jsonは文字列のまま。queued/running/中断unknownと実完了unknownを区別し、caller-known IDと現在kindへ結果を照合できる形にする。
- 検証: pure49件/typecheck成功、7保護（title scalar/duplicate target/data bytes/epoch UUID/実effect/caller-known ID/完了unknown）を個別変異→現物再transform指定FAILED/raw/exactSHA復元後49件成功。T1 delegated taskcheck指摘0。新DTOはまだClientへ結線せずT2で一度に接続する。
- 影響: unplanned_lookups=0。sourceは現在Rust model/types/view/delivery/journal/settings/mutationsと照合し、old schema/alias/default rescue無し。

## D4: transportは一度parse/同期handoff後ACKと実read取消までの2枠を所有する
- 背景: data eventのidはdisplay UUIDなので既存reply整数id判定より前にdisplay familyを区別する必要がある。単純に旧packet(raw)の前で再parseすると全PTYも二重parseになり、循環importでcodecを結ぶ必要もない。
- 決定: protocolのpacketValueを抽出し、Clientは一度だけbounded JSONをparseしてdisplay/既存familyの厳密検査へ分岐する。既存PTYのsafe integer/FRAME上限は維持。display consumerは同期booleanを返し、metadata適用/currentport handoff又は既知stale消費後trueのときだけcaptured subscription/messageへ即ACKする（HTTP/readyRPC/作者完了をawaitしない）。subscribe/frameは既存control queue32/80msを再利用する。
- 本文: Clientが全pane/新旧connection generationで実read/cancel ownerを2枠まで保持する。clearはabortだけで枠を戻さず、fetch結果/reader.cancel完了後に回収。raw UTF8/2MiB/Content-LengthとSoda byte/id/version/no-store/nosniffを照合し、epoch/phase/abortを受取前・chunkごと検査する。
- 操作: 同session cookie＋実welcome connection IDだけを使う。known ID/native intentを一度送信し、mutationのlate replyはunknown、readのlate replyはstale。結果ID/kind/実effectを照合し、再送しない。
- 検証: 新transport23＋旧protocol/client/T1=156 unique/typecheck成功。11保護（同期handoff、実2枠/実cancel待ち、旧readcontext、version/実byte/UTF8、connection header/late mutation/resultID、一度parse）を個別変異→現物再transform指定FAILED/exactSHA復元後156件成功。T2 delegated taskcheck指摘0。全て単独fakeEnv契約で、actual server認可/SDK/served Vue結合は親へ残す。
- 影響: unplanned_lookups=0。raw bodyはT3でvisible/current frameへ結び、close RPCのBusy/失敗でserver preparedを残さないため必要なら最新subscriptionを再登録する。resource再登録とauthor mutation replayを混同しない。T4以降でcurrent clientをmain bundle/実Vueへ結線する。
