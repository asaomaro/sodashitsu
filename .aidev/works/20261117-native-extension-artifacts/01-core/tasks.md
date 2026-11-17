# 作業計画: 成果物current契約／FD／owned IO

## 方針 / 凍結範囲
親01-coreの範囲だけを実装する。新crates/artifactsはcurrent DTOとLinux FS／有限IOのproducerであり、許可型ではない。Serverの認可、token台帳、HTTP／CSP、SDK作者例は後続。親research F5,F6とA4、architecture Coreを起点に、root実装／一次照合、T1〜T3はprotocol／FS／所有に関わるため各taskcheck、最後crossとfresh final、修正再review。各task local commit、途中push無し。

## テスト方針
strict shape／exact decimal／canonical UUID／path／secret redaction、実Linux temp FSのtraversal／symlink／root-child-file置換／FIFO／old stamp／regular-only／metadata前後／offset、実bounded IO queue／caller drop／deadline／shutdown joinをscoped確認する。一保護の負対照は指定FAILEDとexact source復元を記録し、負対照中は他作業を重ねない。実Author／Authority／HTTP／served browserは親へ残す。

## タスク
- [x] T1: strict current artifact値と予算を実装する
  対象: 親research A4、architecture Core、new crates/artifacts/{Cargo.toml,src/lib.rs,src/types.rs,src/request.rs,src/limits.rs,tests/values.rs}、workspace Cargo.toml／lock
  依存: なし
  AC: AC1, AC2, AC4, AC5, AC7
  検証: Open／Close exactshape、decimal string u64/i64とnanos、canonical UUID、相対literal path／byte／成分数、tokenentropy／redacted Debug、duplicateとbudget。taskcheck対象。
- [ ] T2: Linux pinned file選択とbounded preadを実装する
  対象: 親research F5／A4、new crates/artifacts/src/file.rsとFS試験、T1 Open／Stamp
  依存: T1
  AC: AC2, AC3, AC4, AC5, AC7
  検証: root／各成分FD／NOFOLLOW-NONBLOCK、identity／exactstamp／regular／1GiB上限、実symlink／FIFO／置換／変更、64KiB offset／emptyfile／EOF／FD回収、error非漏洩。taskcheck対象。
- [ ] T3: 有界IO ownerと取消／停止joinを実装する
  対象: 親research F6／A4、new crates/artifacts/src/io.rsとowned IO試験、T2 SelectedFile
  依存: T2
  AC: AC2, AC3, AC4, AC5, AC7
  検証: Open／Stat／Read、queue8／実行4／deadline、caller取消とlatecompletionのFD／buffer回収、started blocking jobがshutdown後も所有されること、再受付拒否／panic、実workerを使う。taskcheck対象。
- [ ] T4: 子のscoped test／cross／fresh finalと親への引継ぎを完了する
  対象: 本tasks／親継承AC、Core全差分／test-result／review／walkthrough
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: test／reviewで消化、coding/check件数に加えない。fmt／clippy／全Core／必要負対照／committed外部scoped smoke、cross／fresh finalと修正再review、actual製品認可と全HTTP／UIの未結合穴を親へ明記する。
