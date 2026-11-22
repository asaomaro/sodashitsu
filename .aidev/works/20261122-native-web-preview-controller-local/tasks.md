# タスク · 操作WSからのローカルWebプレビューヘルパー

型、現行の許可、所有表、通常WSを順に実装する。T1〜T4はプロトコル・状態・認証を扱うので各々独立点検、配布検証のT5は横断点検に含める。それぞれの完了時にローカルコミットを作る。

- [x] T1 · 操作WS向けの型と実TCPの同一PC判定を用意する。
      対象: `crates/protocol/src/web_preview/controller.rs`、`runtime/{transport.rs,http.rs,http/preview_origin.rs,ws.rs}` / 調査 R1、R2
      依存: なし
      AC: AC1, AC2
      開始、停止、確認の閉じた入力を既存のUUID・証明型から作る。正規/非正規UUID、追加キー、省略とnull、誤った証明を判定する。公開TCPのpeer・宛先・TLSからしか同一PCの根拠を取り出せず、Host、Originとportを照合し、ForwardedとX-Forwarded-*は存在だけで直接開始の資格を外す。通常の認証済みWSは使え、正しい証明で開始できる。IPv4、IPv6とIPv4-mapped、非ループバック、欠落/重複、HostとOrigin不一致、内部routerを検査する。
- [ ] T2 · 現在の表示許可を読取り、確認の寿命と失効を共有する。
      対象: `runtime/panes/preview{.rs,/viewers.rs}`、`preview-helper/src/probe.rs` / 調査 R2
      依存: T1
      AC: AC1, AC2, AC3
      既存の元WS・表示・runの読取りを使い、表示の取消・更新・期限の境界を同期ゲートで表す。更新前の期限を越える復活を拒否する。同じ元WSでも別表示の証明を消費できず、現行GETの物理writeの手前で保留し、元表示の取消またはrun失効後に解放して、旧本文なしとTCP終了を確認する。確認だけで割当てが増えない。実待受を所有するworkerと、同期停止・消費を行う表のハンドルを分ける。
- [ ] T3 · 予約・証明消費・停止と物理回収を所有する。
      対象: `runtime/ws/preview` 内の管理レジストリー、runtimeの終了待ち / 調査 R1、R2
      依存: T1, T2
      AC: AC1, AC2, AC3
      全体32/33、同じWSの2/3と8/9を別の状態で試す。確認bind前の予約から30秒、期限等号と同期消費までを確認する。別の組の拒否後に元の組は一度成功。同一PCの並行開始は一つの実作業、同じproofは合流込みで成功1件。新しい正しい証明の合流は新枠なしで一度消費する。workerの物理回収を保留している間に次の予約が枠超過になり、同じ証明を消費しない。回収を終えてjoinした後、同じ有効な証明で開始できることを同じ試行で確認する。元のinstanceを破棄した古いworkerが新instanceを解除しない。
- [ ] T4 · 通常管理WSの認証から実行まで結線する。
      対象: `runtime/ws.rs` と `runtime/ws/preview` の操作WS向け入口 / 調査 R1、R2
      依存: T1, T2, T3
      AC: AC1, AC2, AC3
      正規のsoda.v1とユーザー資格で現行の表示を開き、確認、開始、停止を呼ぶ。直接判定の他に物理の証明が必要なWSを試す。開始の準備公開前で保留し、同じWSに届いた停止、表示取消、元WS終了、ログアウトを個々に起こす。受信を止めず、旧成功を返さず、同じinstanceの実回収を待つ。大きすぎる入力と認証のない別経路は公開不可。
- [ ] T5 · 配布releaseと実上流で確認する。
      対象: Linuxの実WS・PTYの試験、`scripts/smoke --preview-controller-local` / 調査 R3
      依存: T4
      AC: AC1, AC2, AC3
      元の管理WSを経由して実上流SSEとアプリWSへ達する。閉鎖の各原因でそれまで使えた上流の切断と同じlistenerへの再接続拒否を観測する。終了の前後に、別WSの同じ上流接続の応答と、同じPTY子プロセスが入力を変換して出力する結果を観測する。独立の手動CLIケースは実Chromiumの認可・POST・SSE・WS、実OpenSSH切断後も独立したローカルを維持することを確認する。外部worktreeのreleaseを固定して新しい起動確認を実行する。
