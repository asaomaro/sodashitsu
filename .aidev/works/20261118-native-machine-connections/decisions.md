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
