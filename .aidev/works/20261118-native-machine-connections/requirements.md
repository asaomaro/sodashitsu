# 要件: 保存したSSHマシンへのnative接続

## 背景 / 課題
利用者の指示は全機能Rust化をaidev/full/autonomousで継続し、taskごとlocal commit、最後に履歴をそのままpushすること。上位20261115-native-sodashitsu T7/T8のoperator/remote work連携には、実際に接続したmachineとその権限・対象・世代が必要。担当観測は20261117-native-agent-observationで受入したが、current Rust runtime/mod.rsにmachine/bridge実行基盤は無い。現在のVue/CLIはlocal current APIだけを扱う。

Rootが機能調査として固定参照HEAD176b202のdocs/machines.md、machine/MachineCatalog.ts・MachineLink.ts・MachineManager.ts、docs/plugin-agents.md/remote-work.mdをread-onlyで確認した。既存の機能は保存したSSH宛先へ接続し、各remoteが自分のserver/PTYを所有する。remote停止やSSH切断と、localの登録削除は別の操作である。これを新規Rust版の現在形式/所有モデルへ直接接続し、旧形式の再現を要求しない。charterは無い。

## 目的 / ゴール
利用者が登録した実SSH接続先のworkspace/端末を、localと区別して確認・選択・操作でき、切断・登録変更・logout・server再開で古い接続の権限や入力先へ誤送信しない状態。後続のoperator/work bindingが架空のonlineや接続先を使わず、実channelの現在性を照合できる状態。remoteのPTYはremote自身が所有し、localの終了で勝手に停止されない状態。

## ユーザーストーリー
- US1: 複数PCを使う利用者として、保存したSSHマシンを実接続してlocalと見分け、remoteの作業先と端末を選びたい。なぜなら別PCの作業を同じ画面から継続し、誤ったPCへ入力しないため。（AC1, AC2, AC3, AC4, AC5, AC7, AC-I1〜I5）
- US2: 連携開発者として、現在の認証・登録・接続世代へ結び付くmachine channelを使いたい。なぜならoperator/remote workの前提となる接続先を推測やlocal fallbackで作らずに済むため。（AC2, AC3, AC4, AC5, AC6, AC8）
- US3: 管理者として、接続/待機/再接続/中継/停止の資源と結果を有限に保ちたい。なぜなら未使用時の負荷や遅いpeerによるlocal端末の停滞を避け、remoteの仕事を壊さず終了できるため。（AC1, AC6, AC7, AC8, AC9, AC10）

## スコープ
### 対象
- 新規native形式のSSH machine登録と通常保存/再開、名称・宛先・有効/無効/削除の管理。新規entityはcanonical nonnil UUID。
- actual SSHとremote Rust serverを結ぶnative bridge/channel、実接続の確認、current machine/connection世代・失効・bounded IO・取消/終了所有。
- 認証済みlocal利用者が現在選んだmachineへ要求・端末観測/入力を送るnative API/CLIの必要な入口と最小Vue導線。local/remoteのID/権限を混同しない。currentサービスの中継対象と制約はresearchでinventory化する。
- private SSH/二つの実Rust server・private設定/key/profile/port/PTY/browserでの結合、恒久smoke、関連回帰/独立review。

### 対象外（後続へ残す）
- reverse/操作委譲のpairing・接続要求、operator/claim/remote_work/MCP/task.prompt、remote work binding/メモ/会話転送、remote preview/desktop/OS mediaの本体。これらは接続基盤後の別workで実装する。
- 全sodactl/TUI/全Vueの完成（上位T9/T13）、他OS正式受入と正式資源比較（T11）、全移行の完了（T12）。このworkで追加するCLI/Web入口自体の動作検証は対象に含める。
- Node版からの初回引継ぎ/旧profile・wire・ID・session形式のreader/alias/互換/本体converter。実SSH設定・known_hosts・資格情報・稼働remoteへの接続や変更。

## 機能要件
- 登録する情報/識別子/上限を現在形式として検証し、invalid/unknown version/重複/オプション注入等を拒否する。通常の新規state初期化/保存/再開は保つ。パスワード・秘密鍵・remoteログインtokenを登録台帳へ複製しない。
- SSHにログインできただけでremote serverへの接続済み/操作可能と断定しない。実bridge/現在serverの応答と対応範囲を確認し、未接続/接続中/失敗/失効/無効を区別する。未知のhost keyや対話認証を無断で承認・回避しない。
- bridge入口の信頼境界を明示し、別OS利用者/ブラウザ/未認証remoteから直接操作できない。OS利用者の権限とOS sandboxを混同しない。local一般Cookie/tokenをremoteやbrowser URL/logへ漏らさない。
- 呼出開始時と採用/送信時に現在のlocal認証、machine登録、接続世代と実channel、remote context/pane/run/input所有を検査する。別machineに同じUUIDがあっても取り違えない。中継対象外や切断時にlocalへ黙ってfallbackしない。
- 利用者が選ぶmachineと表示/要求の行先が一致する。switch/logout/disable/remove/disconnectで旧intent/未送信入力/遅い応答を現在の対象へ適用しない。remoteの起動/停止/削除は明示操作によるcurrent要求だけで行う。
- 未選択machineの端末全文/historyを常時複製しない。接続件数・frame/body/queue/channel・待機/timeout/backoff・fanout等を有限にし、遅いpeerや大量/不正な応答でlocal PTY/別machine/終了を妨げない。
- 受理したIO/SSH child/channel/失効通知をactual settlementまで所有する。取消や切断をremote操作の未実行・成功と断定せず、unknownと既知IDによる確認を区別する。副作用要求/入力の自動再送をしない。
- local shutdown/登録無効/削除/transport切断はlocal接続資源を閉じる操作であり、remote serverやそのPTYを勝手に停止しない。remote通常restartでは旧channel/grantを引き継いだことにしない。
- native現在仕様と境界・失敗時の対応を文書化し、未接続のcapability/providerを告知しない。後続workが参照するmachine/current channel契約を実結線で検証する。

## 非機能要件 / 制約
Rootが外部/一次source・依存の意味と実装を担当。重要状態/保存/protocol/安全/所有taskにtaskcheck、test/doc/見た目だけはcross。全差分のcross/fresh finalと修正再reviewを省かず、actual guard変異→build→named failure→exact復元を記録する。数十file超を見込むため単層subtask等の分割をtasksで決定し、各task local commitを積む。途中push/PR無し、leafで停止しない。

原repo/固定参照/実HOME/SSH設定/key/known_hosts/資格情報/稼働server・PTYは不変更。試験はprivate HOME/cwd/PATH/state/config/SSH key/known_hosts/port/browser/専用peerだけ。既存Node sourceは機能調査のread-onlyで、build/install/runや互換oracleにしない。Node JS拡張・Rust backend/desktop処理・Python音声・Vue/native簡易UI方針を保持する。未検証OSや正式PSS/CPUを受入済みにしない。

## 完了条件（受け入れ基準）
- [x] AC1: current native registryのstrict入力/UUID/通常保存と再開/変更・無効・削除を検証し、秘密や旧形式readerを含めない。
- [x] AC2: private actual SSHとremote Rust serverの実応答で接続状態を証明し、不正peer/未起動/unknown version/EOF/失効/再接続を区別する。
- [x] AC3: actual bridge認証/OS境界/local session/Host-Origin/logoutを検証し、secretや自由なSSH例外/remote内容を不用意に公開せず未認証接続を拒否する。
- [x] AC4: current machine/connectionとremote pane/run/input所有へ要求を結び、同じID/旧世代/切替/登録変更/late結果を誤適用しない。
- [x] AC5: 登録/接続/選択からremote workspace/端末の通常閲覧・入力/resizeと必要なcurrent操作までactual server pair→served Vue/追加CLIで確認し、local操作も維持する。
- [x] AC6: 件数/bytes/channels/queue/時間/再接続/未選択観測が有限で、backpressure/悪いpeer/遅いIO/取消でもaccepted資源と結果をactual終結まで保持する。
- [x] AC7: local stop/disable/remove/disconnectで接続を回収しremote PTYを勝手に止めず、remote restart時の旧current/grant拒否と通常state継続を実processで検証する。
- [x] AC8: 後続operator/work bindingへ渡すactual machine/channel契約と未実装providerの非告知を検証し、権限や準備完了を推測で捏造しない。
- [ ] AC9: 重要guardの実build/指定FAILED/exact復元、関連回帰、重要taskcheck/cross/fresh final/修正再点検、committed独立target恒久smokeが通る。
- [x] AC10: native操作/依存/安全境界/未検証OS・正式性能と上位残機能を文書化し、全移行完了と混同しない。

## 相互作用の受け入れ基準
- [x] AC-I1 開く/閉じる: machine管理と接続先選択へ明示操作で入り、close/Escapeで現在の起点へ戻る。未登録/失敗/無効の理由が分かる。
- [x] AC-I2 確定/取消: 登録・有効/無効・削除・machine切替の対象を確認でき、取消/失敗/結果不明を成功としない。接続先を暗黙に変えず、副作用を自動再送しない。
- [x] AC-I3 キーボード: Tab/ShiftTab/Enter/Space/EscapeとIMEで登録/選択/確認/退出を完結し、必要な情報を通常コピーできる。
- [x] AC-I4 フォーカス: 開閉/現在選択のfocus先を明確にし、remote publication/late/切断・再接続で利用者の別の入力欄からfocusを奪わない。起点消失時は現存UIへ戻す。
- [x] AC-I5 既存操作: 管理中のキー/貼付/wheelをlocal/remote PTYへ漏らさず、接続更新だけで現在の端末widgetや入力先を不用意に再生成しない。

## 未確定事項 / researchへ
現在Rust HTTP/WS/CallerGrant/StateFiles/PTY/CLI/Vueのscopeとremote中継の適合範囲、SSH/OS socketの実認証と安全なremote command構築、native bridgeのframe/多重化/入場/逆圧/actual終了、保存の所有とprobe結果/同時変更、private actual SSH fixtureの実行可能性、machine切替・remote artifact等のURL/同一origin/current HTTP連携、数値予算と分割点をRootの一次調査で確定する。利用者の製品方針判断が必要な事項は現時点でない。
