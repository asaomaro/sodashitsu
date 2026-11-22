# タスク · 接続先マシンのWebプレビューを管理する

ワイヤとAの発行、Bの採用と権限、Aの既存SSH経由の制御、配布の実証の順で進める。T1〜T3はタスクごとの独立点検を行う。T4のフィクスチャ・検証は横断点検で扱う。各差分の試験後にローカルコミットする。

- [x] T1 · Aの型付き発行、開始・停止の対象指定と連携値の寿命を実装する。
      対象: `crates/protocol/src/web_preview/{controller.rs,viewers.rs}`、`crates/server/src/runtime/ws/preview/controller_screen.rs`、`controller` の発行記録 / 調査 F2、F3
      依存: なし
      AC: AC1, AC2
      現在の通常管理WSと機器scopeに限定し、まず `view_id` で値を発行する。Bが発行した `viewer_id` を別に持ち、経路候補として明示した開始・停止の対象だけを採用する。型付きのワイヤで表示連携値とPC証明を区別し、nil・大文字・欠落・余分な項目を拒否する。同じ発行元と組合せの多重要求は同じ値。別A画面・別ログイン、別機器、scopeの世代・期限、Aの切断、全体32件と33件目を観測する。
- [x] T2 · Bの表示権限を連携値の採用、照会、attachと物理回収に結び付ける。
      対象: `crates/server/src/runtime/panes/{preview.rs,preview/viewers.rs}`、`runtime/ws/preview.rs`、`runtime/bridge/{dispatch.rs,realm.rs}` / 調査 F1、F2
      依存: T1
      AC: AC1, AC3
      Bの既存の実端末WSがWatchで受け取った値を両ID・親Origin・現行run・アタッチメントに結び付ける。Bの制限付き管理呼出しで照会だけの有効な参照と通知を得る。照会でBの割当てを作らず、実割当ては同じ認可のattachで取得する。別端末WS・別run・別Origin・別bridge、切断後の旧参照を個別に拒否する。照会中にBでUnwatchまたはrun終了を行い、それぞれでBの照会WSが製品により閉じられてEOFになることを確認する。元画面と同じログインの別画面のPINGが継続する。既存の手動attachも確認する。
- [x] T3 · Aの共通レジストリと既存のSSH・共用ゲートウェイを接続する。
      対象: `crates/server/src/runtime/ws/preview/{controller.rs,controller_screen.rs,managed.rs}`、`runtime/machines/{scope.rs,proxy/websocket.rs}`、`crates/management-client/src/lib.rs` / 調査 F1–F3
      依存: T1, T2
      AC: AC1, AC2, AC3
      現在のA操作WS・Pin・連携値でB照会WSとB管理WSを開き、実チャネルの送受信と回収を所有する。BのUnwatchとrun終了を個別に起こし、製品がB照会WSを閉じること、Aの確認ポートの実TCP再接続が失敗し旧証明で割当てが0件になることを独立に追う。開始に採用する両ID、チャネル、Bの割当てを照合し、実OpenSSHが途切れたときに旧起動成功を公開しない。一度限りの証明とローカル・Bの共有枠を使い、直接の同時開始二件で同じ実割当て・A待受一件、証明の並行消費は成功一件、別接続からの拒否で消費しないことを観測する。Aの書込み保留中の停止、Bの通知、リンク終了、枠と物理チャネル回収を個々に検証する。
- [x] T4 · 固定配布版の実OpenSSH・実上流・継続経路を検証する。
      対象: `scripts/smoke_web_preview_gateway.py`、プレビューの実TCP試験、`scripts/smoke` / 調査 F4
      依存: T1, T2, T3
      AC: AC1, AC2, AC3
      A/Bの隔離サーバーと実OpenSSH、通常管理WS、Bの実PTY、独立したAアプリ・PTYを用意する。B本来のアプリの識別、HTTP・SSE・テキスト/バイナリWSをA待受から確認する。ローカルとBで各WS2/8・全体32の上限を持ち、回収保留中の拒否と解放後の再受付を観測する。現在のBのPTY・プロセスの開始前後を照合する。初回成功の保留中と転送中を分け、それぞれでBのSSH切断・run終了・Unwatch、A操作WS終了・ログアウトを個別に試す。前者は旧成功0件、後者は元A待受のTCP再接続失敗とBの上流SSE・WS両方のEOFを確認する。同じA上流WSの応答と既存PTYの応答は継続する。同じ機器の再接続で旧三値による割当て0、次に新しい許可で転送成功を実証する。固定候補の外部worktreeで新しい入口と手動の既存入口を起動する。
