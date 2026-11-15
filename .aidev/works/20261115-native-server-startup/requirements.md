# 要件: 新規状態で起動するnative server/CLI

## 背景 / 課題
N0のauth/domain/protocol/extension/terminal native化と旧互換基盤撤去が完了した。現在の成果物はlibraryと診断CLIで、製品serverは起動しない。native親T4（N1）を、まず同じPCで起動・認証・状態読取り・通常再起動できる実成果物へ進める。charterなし。

## 目的 / ゴール
新規利用者が隔離したnative stateでRustのsodaを起動し、current tokenでログインしてHTTP/WS/CLIから同じdomain状態を読み、停止・通常再起動して同じcurrent状態を復元できる状態。旧Nodeや変換programに依存しない。

## ユーザーストーリー
- US1: 同じPCの新規利用者としてサーバーを起動しログイン/状態読取りを行いたい。実際に使える基盤を先に得られるから。（AC1,AC2,AC3）
- US2: 利用者として通常停止/再起動とcredential管理を安全に行いたい。不正保存を失わず、重複所有や取消で認証意図を失わないため。（AC2,AC4）
- US3: 開発者としてCLI/実HTTP/WSで現在のAPIを確かめたい。次のPTY/Vue結線を旧API adapterなしで進められるから。（AC3,AC5）

## 対象
Linuxでsoda server起動・明示state-dir/listen・ready表示・private current auth/domain保存・単一process所有・初回token発行・通常login/logout/ローカルcredential更新・read-only domain API・認証済みWebSocket/read-only query・sodactlの接続/状態読取り・正常停止/通常再起動。機密値は認証操作に必要な明示出力以外へ記録しない。初期domainは空でもよく、PTYを起こしたと偽装しない。

## 境界 / 次のwork
最初のrunnable sliceは同じPCのloopbackだけへbindし、TLSを実装するまでは非loopback bindを明示拒否する。LAN/TLS/remote接続は親T4の次sliceで実装し、ここで親T4全体を完了にしない。live PTY/mutation/再接続は親T5、VueはT6、他の製品service/TUI/desktop/media/他OS/正式性能は親後続。今回はconverter/旧形式reader/旧API bridge/旧process引継ぎを実装しない。

## 機能 / 非機能要件
- F1: sodaをbuildして実起動できる。state-dirは明示でき、試験はtemp/port0。ready後に接続可能で、失敗時に成功readyを出さない。終了/設定不備/所有競合を判別できる。
- F2: native AuthService/SessionDocument/保存primitivesを直接利用する。missing stateだけを新規初期化し、不正/未知版/権限不備は拒否・非上書き。単一server所有を通常起動/重複起動/crash/restartで検証する。
- F3: 生成256bit token/sessionとverifier保存を維持。login/logout/通常のcredential更新と失効を実transportへ接続し、cookie/Host/Originを検査する。初回token紛失でも明示した同じPCの管理操作で新しいcredentialへ更新できる。管理操作で稼働serverの所有を横取りしない。
- F4: HTTPとWSはcurrent native APIの状態を読み、CLIからも同じsnapshotへ到達する。認証不備/不正method/入力上限/不正Origin等は拒否。WSはlogout/失効/停止で操作権を保持しない。
- F5: input/body/message/接続/queue/worker/期限を明示的に制限し、任意payloadを無制限保持しない。accepted auth/save intentはcaller切断で取消済みや完了と誤認せず、settlementまで所有する。停止時に受理を止め、接続/処理/保存を回収する。
- F6: current CLI利用手順と未対応範囲を記す。既存debug CLIの通常機能を維持し、旧API aliasは作らない。
- F7: full/autonomous aidev、root実装/一次source照合、重要taskcheck/cross/fresh final/committed外部smoke、各task local commit。全task完了までpushしない。元repo/固定参照/実資格情報/state/稼働processは変更しない。

## 完了条件
- [ ] AC1: release sodaが隔離state/loopback動的portでreadyとなり、current CLI/実HTTP/WSから利用できる。非loopbackはTLS未実装として拒否。
- [ ] AC2: private current auth/domain保存・不正非上書き・missing初期化・UUID維持・単一所有・通常停止/再起動を実process/IOで確認。
- [ ] AC3: login/read/logout/credential更新と失効、Host/Origin/認可/limitsの正負をHTTP/WS/CLIで確認。旧adapter不在。
- [ ] AC4: accepted intent/保存の取消・切断/停止とsettlement・connection回収を検証し、未確定結果を成功扱いしない。
- [ ] AC5: compile/static/適切な回帰負対照/実release外部smoke/独立点検・review/タスク別local着地とdocsを揃え、親T4残りTLSと次PTY/Vueを明記して継続。

## 調査へ送る事項
current HTTP/WS依存とfeature/MSRV/ライセンス/有界性、AuthStorage実IO/単一所有とshutdown、API shape/transport認可とCLI、実process検証の具体境界をrootが一次資料とactualsourceで調べる。複数責務/非同期所有を跨ぐためresearch/architectureを実施する。数十file以内の実装sliceに限定し、必要なら明確な独立seamで追加workへ分ける。
