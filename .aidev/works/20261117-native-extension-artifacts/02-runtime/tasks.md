# 作業計画: actual artifact runtime／HTTP／CSP

## 方針 / 凍結範囲
親02-runtimeに従い、Core consumerをactual run／現在Source／UUID binding／明示project／script gateへ結線する。読み出せるfileであることを製品許可と同一視しない。親research A1〜A5、architectureのBroker／CurrentTarget／HTTPを起点とする。root実装／一次照合、重要3taskcheck、最後cross／fresh finalと修正再review。各task local commit、途中push無し。完成SDK／全served UI受入は後続／親。

## 検証方針
actual Controller採用RunContext／Authority、Source現在document、同じglobal script Modelをprivate fixtureで使用する。literal作者peerは実NDJSON producerとして使い、偽grant／fake screenを認可の証明にしない。実HTTP GET／HEAD／namespace／current変更／slow／cancelを検証し、開始済みCore IOとserver leaseを最後まで所有する。一保護の負対照と指定FAILED／exact復元、他作業との非重複を守る。子の未結合穴をtest-resultへ残す。

## タスク
- [x] T1: actual target認可と有限参照／owned open／失効を接続する
  対象: 親research A1〜A4、new runtime/artifacts/{mod,targets,owner,open}.rsと試験、apps/targets.rs current helper、displays/mod.rs script gate、extensions/control.rs／Hostの接続とshutdown、workspace/server依存
  依存: なし
  AC: AC1, AC2, AC3, AC5, AC7, AC-I2
  検証: actual run／key／digest／scope／UUID instance／明示project／宣言available、Registry→Source→Display→Artifact順、open予約128／run8／4open／rate10、IO後最終検査／caller取消／reply送信失敗／15分expiry／Source-run-script-stop失効、Core started join。taskcheck対象。HTTPはT2へ残す。
- [ ] T2: current再検査付きGET／HEADと有界streamを接続する
  対象: 親research A4,A5、runtime/artifacts/{body,http}.rs／lease状態と試験、runtime/http.rsのstrict route／preflight、Shared／Host accessor／transport drain
  依存: T1
  AC: AC2, AC3, AC4, AC5, AC7
  検証: bearer strict64hex／single path／query／Origin／GET-HEAD-405／no session代用、async stat後header前再検査、64KiB pread前後current／generation／metadata、4stream／15秒寿命／5秒待ち／20秒接続制限、bodydrop／active取消／FD回収／server lease。taskcheck対象。
- [ ] T3: artifact隔離headerとorigin-path限定CSPを接続する
  対象: 親research A5／F8〜F10、runtime/assets.rs／http/artifacts.rsとheader／TLS Host fixture
  依存: T2
  AC: AC4, AC5, AC6, AC7
  検証: kind固定MIME／no-store-no-referrer-nosniff／Permissions-Policy／opaque sandbox、artifact default-src none／connect-frame-worker禁止、script frameだけvalidated current scheme-origin/pathへ限定frame-src、本体／staticのpolicy保持、Host注入／別API／外部は非許可。known bearer自己navigationを禁止と誤説明しない。taskcheck対象。実DOMは後続。
- [ ] T4: 子scoped test／外部smoke／cross／fresh finalと親引継ぎ
  対象: 本tasks／親design、runtime全差分／test-result／review／walkthrough、private native server起動試験
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I2
  検証: test／reviewで消化、coding/check件数へ加えない。関係scoped＋既存server／controller／apps／display回帰、必要負対照、committed外部private実server／IO smoke、cross／fresh final／strict verify。actual Rust-Node作者例／served Vueとkeyboard／focus／PTY-inputの未結合穴を親へ渡す。
