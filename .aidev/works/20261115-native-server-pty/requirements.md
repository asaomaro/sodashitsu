# 要件: native serverのworkspace/PTY操作とcurrent保存

## 背景 / 課題
親T4の実server/TLS/CLIは34bbfe6、継続端末と実PTY probeはad70fccで完了。製品runtimeはまだimmutableなreadonly domainを返し、実PTYを操作できない。次に現在のRust domain/IO/auth/継続端末へ利用者の操作を直接結線する。charterなし。

## 目的 / ゴール
新規Rust serverへ認証した利用者がworkspaceを作り、そこで所有shellを新規起動し、raw入力/出力状態の閲覧/resize/停止/再起動/削除を実transportで行える状態。current domainの変更を保存し通常server再起動で同じUUID/configを読み戻す。Nodeや既存プロセス・旧形式の引継ぎを含めない。

## ユーザーストーリー
- US1: 利用者として認証済み接続からworkspaceとshellを作って操作したい。Rust基盤で実際の作業を始めるため。（AC1,AC2）
- US2: 利用者としてcurrent workspace設定を保存し、再接続/再起動後も同じ対象を指定したい。UUIDを変えず日常利用を続けるため。（AC2,AC3）
- US3: 管理者として切断や停止でも子process/保存/入力の結果を曖昧な成功にしたくない。資源と状態を正しく回収するため。（AC3,AC4,AC5）

## 対象 / 対象外
current native domainのworkspace作成/削除・paneの新規shell起動/停止/再起動・raw入力/resize・有界端末状態の閲覧、認証済みHTTP操作、既存HTTP/WS state_readの動的状態反映、current domain保存と通常再起動、実process smoke/docs。最初のworkspaceは通常の1tab/1pane、shellは明示したabsolute program pathをargv解釈せず実行する。

WSの継続output配信/再接続用sequence・terminal snapshot protocol・Vue操作は直後のsliceで扱う。本leafでも切断後にHTTPで現在状態/出力を再取得できる。分割/agent argv/hooks/extension routing等は親後続。旧format reader/Node→Rust移送/既存FD adoption/兼用API/不正保存救済は作らない。実稼働server/PTY/state/credentialsと元repo不変更。正式OS/性能は親後続。

## 機能要件
- F1: 認証済みcurrent APIからabsolute cwd/programを指定し新規workspace/UUID/tab/paneを作成し、そのshellを実PTYとして動かす。起動失敗/設定不正/容量超過/保存失敗で成功したと表示しない。
- F2: paneへのraw bytes入力、native terminalの現在状態/metadata/状態/終了結果の有界閲覧、PTY/native両方のresize、停止・同じUUIDでの新規起動、workspace削除を提供。Ownerだけqueryを子へ返し、同期期限をidleでも駆動。入力queue Fullで未送信を消失させない。
- F3: current SessionDocumentのUUID/config/参照整合を検証して保存し、通常restartで同じnative状態を読む。未知version/不正shape/権限不正を非上書きで拒否。再起動後の保存paneは実processの存在と区別し、明示startで新規子を起こせる。process/画面全体を旧版から引き継ぐreaderは作らない。
- F4: auth/Host-Origin/TLS/strict input/budget/失効を全操作へ適用。read-only endpointが古いdomainを永久に返さない。idはUUID、現在のCLIを不用に壊さない。JSON schema/producer-consumerを同時に直接更新し段階bridgeを作らない。
- F5: active pane/queue/input/output/snapshot/process開始/IO/期限を有限化。accepted操作はcaller取消だけで放棄せず、保存/失効/起動・停止/未送信inputの所有と完了/不明/取消を区別。global stopはadmissionを閉じ、accepted仕事と子/IO/leaseをsettleしてから成功扱いする。開始済みOS syscallの強制中断を保証しない。
- F6: root実装/一次照合、重要taskcheck/cross/fresh final、committed外部smoke、task毎localcommit、最後までpush無し。数十file内のsliceで進め、WS/Vue結線を次へ残して親T5全体の完了と混同しない。

## 完了条件
- [ ] AC1: release serverの隔離HTTP/TLSから認証・workspace作成・実shell入出力/現在の端末状態読取り・resize・stop/start/deleteを完了し、read-only HTTP/WS stateが動的domainを返す。
- [ ] AC2: native Unicode/VT/query唯一owner/idle同期期限、閉じた接続から再読取り、入力/resize/不正UUID・形・権限/容量超過の正負を確認。
- [ ] AC3: UUID/configの保存→通常restart→同一IDで明示startを確認。不正current保存の非上書き、保存/起動/削除失敗を成功扱いしない。旧reader/移送なし。
- [ ] AC4: active/queue/chunk/snapshot/時間の予算、client disconnect中のaccepted保存/起動/停止、Full/child終了/FD/停止/worker settlementとlease回収を確認。
- [ ] AC5: scoped回帰/必要な負対照/allconsumerstatic/release+committed外部smoke/独立review/local着地と利用手順・親T5の残範囲を記録し、WS配信/Vueへ継続。正式OS/性能を未完了で残す。

## 調査へ送る事項
current immutable Shared.documentから動的domain所有者へ、StateFiles writer/IO/lease、auth/Clients/shutdown連携、PTY spawn/queue/終了とLiveSessionの同期deadline、現在のdomain model/validationと全HTTP/WS/CLI consumer、snapshotの有界表現。research/architecture必須。
