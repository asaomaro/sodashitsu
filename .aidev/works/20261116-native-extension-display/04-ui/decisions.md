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
