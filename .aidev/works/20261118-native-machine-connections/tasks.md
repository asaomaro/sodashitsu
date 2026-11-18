# 親計画: native SSH machine接続

## 実装方針 / 分割判定
requirements全15AC、designのnative schema/予算/current auth、architectureの責務/strict wire/実所有を正典にする。数十fileにまたがり、codecだけ/SSHだけ/UIだけでは利用者の実remote操作を受入できない高結合機能のため、01-core→02-bridge→03-ssh→04-proxy→05-uiの単層subtaskに分割する。親は統合test/review/deliverのみで、親codingを作らない。rootが実装と一次source/依存照合を担当する。

## 順序 / リスク
下の依存と兄弟dependsOnに従い、共有auth/Shared/transport/HTTP/WS/Appはproducer順で直列に変更する。子はtasks/coding/test/review、親へ戻って全15ACを統合検証する。重要な状態/保存/protocol/認証/所有taskは子taskcheck、docs/見た目/testだけは子crossへまとめる。全子と親のcross/fresh final、修正再点検を省かない。各taskは検証後local commit、途中push/PR無し。

SSHログインだけでonline/操作可能としない。actual OS peer→Bridge Auth/realm→current scope→B実WS/input所有を切らない。catalog既知effectは取消後も正しくpublish、unknownは閉鎖、runtime receiptを再開時に再実行しない。same peer/realm resumeとnew peerのview寿命を区別し、old job再送/黙示local fallback無し。B PTY所有をA終了でstopしない。

## 検証方針
子はunit/契約/所有の担当sliceを検証し、二server/SSH/served Vue/CLIの共同受入は親に集約する。重要guardは実変異→build→指定FAILED→SHA/bytes完全復元、変異中は他編集/実行/点検を重ねない。private HOME/PATH/cwd/state/key/known_hosts/config/port/PTY/browserのみ。既存稼働環境/原repo/固定参照は不変更。actual第二UID processの未実施とkernel由来mismatch経路試験を分け、sameUID positiveを別UID検証済みと言わない。committed外部worktree/独立target恒久smoke、served JS/CSS両一致、tracked cleanを確認する。関連全体testは根拠無しに二重実行しない。

## タスク
- [x] T1: strict registry/operation DTO/finite wire/flowを01-coreで子reviewまで完成する
  対象: research A1、architecture pure core、01-core、Cargo.toml/lock、crates/machines/src/{profile,registry,operations,limits,wire,control,flow}.rs（新）
  依存: なし
  AC: AC1, AC2, AC4, AC6, AC8, AC9
  点検: strict入力/状態/credit/seq/closingを子taskcheck、子cross/fresh final。
  検証: UUID/target/path/duplicate/version/予算、known reference/runtime、frame分割/不正/EOF/sequence/credit/半閉鎖/close/有限queue。OS/auth/実SSHを偽ってこの子で受入しない。
- [x] T2: B実endpoint/OS認証/realm/既存service中継を02-bridgeで子reviewまで完成する
  対象: research A2–A5/F13–F14、architecture B、02-bridge、auth/{secret,crypto,model,state,worker,cookies}.rs、runtime/bridge（新）、runtime/{storage,mod,transport,http,ws,lifecycle}.rs、bin/soda.rs
  依存: T1
  AC: AC2, AC3, AC4, AC6, AC7, AC8, AC9
  点検: endpoint保存/identity/OS/Auth/realm/役割/実IOを子taskcheck、子cross/fresh final。
  検証: private actual Unix＋kernel peer UID＋checked root/current instance、normal credential保存不変/Bridge domain非Cookie、logout/reset/realm expiry/resume、実service/shared budget/取消/実join、固定CLI binary relay。二server共同受入はT6。
- [x] T3: A catalog操作/SSH child/current link/有限muxを03-sshで子reviewまで完成する
  対象: research A1–A5、architecture A ownership/catalog、03-ssh、runtime/machines/{catalog,operations,link,mux,scope}.rs（新）、Shared/storage/cleanup
  依存: T2
  AC: AC1, AC2, AC3, AC4, AC6, AC7, AC8, AC9
  点検: 保存effect/current/caller/SSH/queue/失効/再接続/終了を子taskcheck、子cross/fresh final。
  検証: single writer/actual save/publication/none-unknown/cancel/oldboot/TTL、private owned SSH handshake、fair/backpressure/slow/EOF/bad peer、slot/child drain、same realm resumeとnew instance、remote PTYへstopを送らない。no active profileの無pollも確認。
- [x] T4: local認証proxy/metadata購読/最小CLIを04-proxyで子reviewまで完成する
  対象: research A3–A5、architecture proxy/summary、04-proxy、runtime/machines/proxy.rs（新）、runtime/http/machines.rs（新）、HTTP/WS/lifecycle、sodactl/src/{main,client,machines}.rs
  依存: T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC9, AC10
  点検: actual CallerGrant/scope/physical pin/allowlist/forward分類/購読/CLI解決を子taskcheck、子cross/fresh final。
  検証: actual API管理/known refs/scope、未認証/Host-Origin/logout、same UUID/late/old gen拒否、B input grant保持、送信後unknown/非再送/secret非転送、readonly providerのみ、metadata bounded coalesce、CLI list/change/status/cancel/state/pane read。
- [x] T5: immutable scope/管理dialog/選択/端末viewを05-uiで子reviewまで完成する
  対象: research A6–A7、architecture consumer、05-ui、web/src/{machine-model,machine-client,machine-scope}.ts（新）、components/{MachineManager,MachinePicker,WorkspaceSession}.vue（新）、App/client、browser tests/JS-CSS/dist/docs/scripts
  依存: T4
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC9, AC10, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  点検: strict DTO/actual intent/current owner/退出/非漏洩入力を子taskcheck、見た目/docs/test-onlyはcross、子fresh final。
  検証: root accountとimmutable workspace owner分離、dirty/known unknown/runtime restart/同UUID/new peer/late、same realm reconnectでDOM保持、unsupported readonly owner/view、native dialog/Tab/IME/clipboard/wheel/focus/他modal、恒久served smoke/JS-CSS一致。全SSH経路共同受入はT6。
- [ ] T6: 親全15ACの実結線/独立review/local deliverと上位台帳同期を行う
  対象: 全15AC、actual OpenSSH→Rust bridge→B server/remote PTY＋A served Vue/CLI、scripts/smoke、private fixture、docs/machine-bridge.md、docs/migration/progress.md/上位tasks
  依存: T1, T2, T3, T4, T5
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC9, AC10, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  点検: 自前product差分無しの統合検証を単独taskcheckに数えず、family cross/fresh final。修正は担当子codingへ戻してtest/review。
  検証: 親統合test/review/deliverで消化。private actual SSH/二server/通常workspace構造・PTY閲覧入力resize、同UUID/current/grants/host-origin/auth/失効/unknown、A stop/disable/remove/EOFでもB PTY存続、B再開UUID継続/newinstance、backpressure/slow/malformed/有限budget、全UI5ACとCLIのactual経路。committed独立target smoke/strict coverage/verify、履歴そのまま保持。未対応remote consumer/operator/上位T7–T13/他OS/正式性能は台帳へ残し次workへ進む。
