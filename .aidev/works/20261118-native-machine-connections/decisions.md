# 決定記録

## D1: machine接続をoperator/remote workの実producerとして先行する
- 上位native T7 operator/task.prompt/desktop routingとT8 work binding/remoteは、実machine/channelと権限固定を必要とする。担当観測familyを9cda157で受入したが、Rust runtimeにはmachine/bridge接続が無い（runtime/mod.rs、現sourceファイル一覧をRootが確認）。
- 全移行をautonomousで継続する利用者指示から新規full workを選ぶ。原資料docs/machines.md、machine/MachineCatalog・MachineLink・MachineManager、docs/plugin-agents.md/remote-work.mdをRootがread-onlyで確認し、SSHで動く実remote serverを扱うproducerを先行する。既存workを再実装するものではない。charter/backlog無し、同じfeature branchでtask local commit、途中push/PR無しを維持。
- まず保存したSSH machineのnative registry/実bridge/channel/current auth/接続状態と、remote targetを明示した通常workspace/pane操作の最小Web導線を対象にする。reverseの操作委譲/pairing、operator起動/claim/remote_work/MCP/task.prompt、desktop/mediaは別の後続workへ残し、対応済みと告知しない。全migration scopeは削減しない。
- Registry/transport/runtime/proxy/CLI/UIにまたがる多数fileが見込まれるため、requirementsでscopeを分け、research/design後のtasksで単層subtaskの分割を判定する。方式・wire・予算・初期化/再接続の細部はresearch/designで確定し、旧Nodeのsession/ID/wire/定周期や保存readerを再現しない。

## D2: Rootの一次調査とprivate実現性実験
- OpenSSH公式manual/Paramiko公式とinstalled4.0.0/Tokio1.54.1 source、Rust current Auth/CallerGrant/Clients/transport/storage/HTTP/WS/Client/assetをRootが直接照合した。public外部source検証を別agentへ委譲しない。research.mdに索引と事実を残す。
- private SSH公開鍵/known_hosts/固定remote command/binary往復、private Cargo projectのsafe Unix abstract socket/双方kernel peer UID/IO joinを実行し成功。製品接続完了や別UID拒否の受入と混同しない。実ユーザーのSSH、追加daemon、token/keyの複写を使わない。
- 未確定の設計事項はcurrent callerのephemeral realmと再接続/receipt owner、長いstate_dirとendpoint、HTTP/WS/API allowlist、artifact/opaque iframeの扱い、予算/分割。一般session IssueSessionは永続枠へ書くという事実を踏まえ、単なるCookie/URL差替えを実認証の代用にしない。

## D3: 設計方針（autonomous / human gate無し）
- native registryはserver単一writer/known operation ID、SSHはfixed soda bridge＋bounded stdin設定、remote bridgeはprivate endpoint参照＋safe abstract Unix socket/双方UIDを採る。pathname socketは長いstate_dirとstale socket cleanupを増やすため採らない。proxyはcurrent HTTP/WSをvirtual byte channelへ結線し、old Node wire/HTTP token複写を使わない。
- bridge callerは実Unix peerの根拠から発行するephemeralでdomain-separatedな内部Secretとrealmにする。一般IssueSessionの永続枠は流用せず、一般Cookieとしてparseした同じ文字列では認証されない。local Cookieはremoteへ送らず、入力ConnectionGrantはremote実WS leaseが発行する。
- 短い切断では専用resume capabilityと同じremote instance/realmを照合し、receipt ownerを有限に保持する。入力/副作用を自動再送しない。remote/A server restartの旧能力を保存・handoffしない。
- このworkのremote consumerは通常workspace/terminal/構造操作とreadonly files/work/agent観測へ限定する。artifact/opaque iframeとplugin rendererのmachine scopeは後続T13/連携workへ明示して残し、unsupported表示/非告知とする。local既存機能は維持する。全migration scopeは削減しない。
- URIだけを可変にする案は旧job/同UUID/入力先の取り違えを招くため採らない。scope immutableのworkspace viewを明示switchで入れ替え、background更新ではkeyを変えない。dirty/未確定操作の退出確認と既知IDを維持する。

## D4: Design R1の既知ID寿命を明確化
- should1を受け、catalog保存revisionとruntime内receipt/dedupを分離した。全change/status/cancelはbootごとのruntime_idを含む。旧bootのoperation IDを再実行/未実行にしない。保存済みの現設定はcatalogから確認し、新たな操作は明示の新参照とする。receiptを保存へ追加する案は一回分のSSH/probe意図を通常restartで復活させるため採らない。
- remote readonly filesはowner/view双方で編集/saveを閉じ、未設定PJをlocalや非対応App設定で代用しないこともconsumer節へ明記した。公開scope/全15ACは不変更。

## D5: 構造の分離と厳密wireの具体化
- 純粋codec/registry、B bridge/auth/realm、A SSH/registry owner、A authenticated proxy、Web/CLIを分ける。bridgeはactual Shared/Clients/Authをcloneして使い、独立した偽server/serviceを作らない。一般Secretのnormal wire/hashは維持し、Bridgeだけ内部domainを持つ。
- 同B instance/realmの検証済resumeでは論理scope leaseを保持し、physical link pinをatomicに差し替える。old jobsはold physical pinのまま失効させ、副作用を再送しない。new peer instance/targetは別scopeで、dirty/unknownを確認せず自動view破棄しない。
- Connect→private Attach→Helloのbootstrapとframe exact shapesをarchitectureで具体化する。これはdesignのnative/current/36byte header/予算を変更せず、codingでfieldやauthorityを推測しないための補足。

## D6: strict roleと残control値の統一
- 背景: Architecture R1でterminal/terminal-clientのenum不一致が検出された。
- 決定: designのterminal-clientへ統一し、Resume成功もRealmReady、Close/Goaway reasonの有限enumを明記する。
- 理由・代替案: aliasはunknown拒否を曖昧にし不要な互換処理を増やすため作らない。
- 影響: scope/予算/全15ACは不変。Coreと両端が同一wire契約を使用する。

## D7: 親統合と単層5子の計画
- 背景: registry/OS Auth/SSH/proxy/Vueは共同接続でのみ全15ACを満たし、数十fileを超える。
- 決定: Core→B bridge→A SSH→proxy/CLI→UIの5子。親T6はcodingではなく統合test/review/deliverで消化する。
- 理由・代替案: 一括差分は所有/認証の独立点検を難しくし、独立work化は接続前のsliceを製品完成に見せる。実装はroot直列で、点検だけ別context。
- 影響: 子reviewまでtask local commit。親全結線が通るまではmachine対応済みとしない。全移行は止まらず継続する。

## D8 別マシンの HTTP 結果と WebSocket 入場を照合

- A の台帳やチャネルを確立する制御メッセージの結果が分からない場合でも、B へ対象 HTTP の DATA を送信していなければ、その利用者の変更は送信前の接続失敗として返す。物理送信後の確認喪失は結果不明として残す。
- 同じ realm に復帰した直後でも、古い物理接続を指す upgrade は拒否する。A が HTTP のヘッダーと WebSocket パスの固定位置 をそれぞれ読み、同じ照合を通す。相手に転送するパスに識別子を加えない。
- この WebSocket 契約のサーバー側・Vue 側・配信 asset は同じコミットへ含める。Vue で中継側固有の HTTP 結果を表示する変更は次のコミットで扱う。
- 作業開始時に計画した利用手順は、子工程が整備した既存の `docs/machine-bridge.md` に統合する。

## D9 ローカル着地と後続

利用者の指定どおり各タスクのコミットを保持し、この作業の着地はローカルで記録する。リモートへの送信は Rust 移行全体の完了時にまとめる。比較元 `9cda157` からの製品差分で規模を計測した。続く作業は、質問・表示・エージェント報告や作業先固定に必要なペイン内CLIの接続を扱う。
