# 親計画: native成果物配信family

## 分割判定 / 凍結境界
architectureの責務を高結合な3子へ単層分割する。current契約／IO producer→actual認可／HTTP producer→SDK／browser consumerの順。root実装／一次照合、重要taskcheckとcross／fresh final、修正再review、taskごとlocal commit。途中push／子deliver無し。数十fileの一括実装を避け、親が全結合を受入する。

- 01-core: 新crates/artifactsとworkspace依存、strict Open／Close／Stamp／Token／limits、Linux pinned root／path component／regular FD／正確なmetadata／pread、有界IO4／queue8と取消／started join。server Authority／Source／参照台帳／HTTP／実SDK consumerは担当せずfeaturesをまだ広告しない。
- 02-runtime: Core consumer。actualRunContext／Authority／Source／UUID instance／明示project／script gateの認可snapshot、予約／参照／expiry／rate／open job／stream世代／回収、ScreenPorts／server起動停止、GET／HEAD／namespace／headers／current再検査、origin/path限定CSPを所有。SDK完成例／全served UI受入は担当しない。
- 03-sdk-browser: current contractのRust／Node SDK型／作者例、named開閉／opaque nested表示／keyboard／focus／late応答、現在docs、実Rust／Node／current grant／native HTTP／served browserの親結合試験と恒久smoke入口を準備する。server認可とCore実装を別のfixture成功で置き換えない。全結合受入は親へ残す。

## 検証方針
strict current値／OS FS race／FIFO／FD／read offset／metadata、owned IO cancellation／queue／shutdownを01でscoped確認。02はactual run／Authority／Source／script policy／accepted open／HTTP stream／HEAD遅いstat失効をprivate fixtureで確認。03はSDK契約と実DOMを確認する。各子はtest-resultの未結合穴を残し親で一件ずつ閉じる。テスト追加／docsだけはtaskcheck対象外、状態／protocol／security／FD／所有は対象。最終cross／fresh finalは省かない。

一保護だけの負対照／実build／指定FAILED／exact sourceとassets復元。負対照中に他edit／build／reviewを重ねない。runner skip／filter／Node別version／同case再実行をpassedへ加算しない。committed外部targetの恒久入口へ成果物を加え、同じ全suiteを理由なく重複しない。

## タスク
- [ ] T1: current値／Linux FD／owned IO producerを子reviewまで受け入れる
  対象: research A4／F5,F6、architecture Core、crates/artifacts、Cargo.toml／lock、01-core
  依存: なし
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: strict shape／exact整数／secret redaction、path／symlink／FIFO／race／metadata／pread、finite queue／caller drop／started join。actual認可とHTTPは親へ残す。
- [ ] T2: actual runtime／HTTP／CSP producerを子reviewまで受け入れる
  対象: research A1〜A5、server/runtime/artifacts／apps/targets／displays／ScreenPorts／startup／transport／http／assets、02-runtime
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I2
  検証: actual current grant／binding／project／script gate、予約とreply取消、stream generation／current HEADとGET／expiry／queued-active shutdown／有限枠、strict bearer routeと限定header。実SDK／全画面は親へ残す。
- [ ] T3: current SDK／browser consumerと親結合入口を子reviewまで受け入れる
  対象: research A6,A7、両SDK現在型／新作者例、served browser試験／docs／scripts/smoke、03-sdk-browser
  依存: T2
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 両SDK strict入力と正確stamp、named開閉と不明no replay、opaque nestedDOM／fetch-frame拒否／known bearer限界／keyboard／late focus／PTY入力、実結合入口と外部smoke準備。
- [ ] T4: 親の全結合／独立review／local deliverと次機能継続
  対象: 親12AC、全子test-result未結合、実Rust／Node／Authority／nativeHTTP／servedVue、外部committed smoke／進捗
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: test／review／deliverで消化、親coding無し。actual結合／大きなfile／失効／不明／隔離／全回帰と必要負対照、親cross／fresh final／strict verify／local commit後もT7 task／desktopと上位残機能へ自律継続する。
