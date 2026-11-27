# 設計 · Linuxローカルの過去セッションを別ペインで再開する

## 方針

[要件](requirements.md)を、現行Rustの認証済みWebSocketの検索と一回の再開に結線する。通常UIから履歴を辿り、既存の端末への移動と入力の処理を使う。記録の形式・探索、サーバーの起動所有と公開APIは現行の契約を維持する。

## 依拠する既存の事実

- R1。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` のWebは「その他」からセッション履歴を開き、種類・見出し・フォルダ・IDで検索し、選択した行の「別ペインで再開」から端末へ戻る。端末版は「セッション履歴」へ移ると検索語なしの一覧を取得し、上下とSpaceで選択を再開し、Escで閉じる。固定版はクライアントで分割して再開RPCを送る。 [固定版の説明](/workspaces/sodashitsu-main-live-assistant-agents/docs/agent-conversation.md#過去セッション) [Webの一覧と再開](/workspaces/sodashitsu-main-live-assistant-agents/packages/web/src/dashboard/PastSessions.vue#L17) [端末版の取得](/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/modes/ConversationDialog.ts#L71) [端末版のキー](/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/modes/ConversationDialog.ts#L208)
- R2。Rustの `agent_sessions` は省略可能な `kind`、`query`、`limit` を受け、`sessions/partial` を返す。各行は `kind/session_id/title/cwd/updated_at` で `cwd` はnullable、更新時刻はUnixミリ秒。検索は現行サーバーで種類、完全ID、見出し、cwdの大小文字を区別しない部分一致。検索語は復号後200 UTF-16単位まで。エスケープすると1単位が最大6バイトになるため、現行WSは符号化済みの要求全体に2 KiBの別枠を使う。表示側は既定の100件、一覧の応答は最大1 MiB。IDは現在の検証済みセッションIDで、必ずしもUUIDではない。 [検索語の単位](../../../crates/protocol/src/agent_history.rs#L41) [符号化後の枠](../../../crates/server/src/runtime/ws/history.rs#L16) [WSでの適用](../../../crates/server/src/runtime/ws.rs#L1516) [200・201単位の実WS試験](../../../crates/server/src/runtime/panes/tests/agent_history_ws.rs#L55) [一覧の応答上限](../../../crates/protocol/src/agent_conversation.rs#L11)
- R3。Rustの `agent_resume` は基準の `workspace_id/pane_id/run_id`、選択した `kind/session_id` を一件受け、新しい `workspace_id/tab_id/pane_id/run_id` を返す。サーバーは受信した基準の現行性とPJ設定を照合し、PJ未設定なら基準端末に保存された起動cwdを使う。履歴行のcwdは表示用。選択した記録と作業先は起動の確定段階でも再照合し、接続資格・基準runを既存の起動許可が保護する。確定後は既存の所有処理が一回の実行を回収まで扱う。子の固定引数はClaude Codeが `--resume ID`、Codexが `resume ID --cd CWD`。 [WS入口](../../../crates/server/src/runtime/ws/history.rs#L104) [応答](../../../crates/server/src/runtime/ws/history.rs#L206) [基準と作業場所](../../../crates/server/src/runtime/operator_requests/resume.rs#L95) [確定条件](../../../crates/server/src/runtime/operator_requests/resume.rs#L173) [先行受入](../20261120-native-agent-session-history/design.md)
- R4。Vueには現行管理クライアントと、既存forkが使う子の確定位置への移動がある。通常端末版は既存の管理クライアント、ポップオーバーのキー隔離、現在のtabを読み直して子のrunを確認する処理を持つ。 [Vueでの子移動](../../../web/src/components/WorkspaceSession.vue#L709) [管理クライアントの送信結果](../../../crates/management-client/src/lib.rs#L248) [TUIでの接続復帰とrun選択](../../../crates/tui/src/view/tab/agent_fork.rs#L409)
- R5。既存の隔離履歴試験は、試験用環境の記録と起動用fixtureを使い、既定作業先、履歴cwd、実PJを分けている。受領した子のrun、実cwd、固定argv、起動回数を観測する。 [既存fixture](../../../scripts/smoke_agent_history.py#L21) [観測](../../../scripts/smoke_agent_history.py#L110)

## 画面から再開まで

1. Linuxローカルの管理接続から履歴を開き、初回に `agent_sessions` を呼ぶ。Webは種類と検索語を確定して同じ経路で再取得する。TUIは固定版と同様に未絞り込みの一覧を使う。認証、物理WS、表示寿命と検索操作を識別する。新しい検索を確定した時点、または認証・物理WS・表示の世代が変わった時点で、描画済みの旧一覧・選択・再開操作を解除する。旧行に残ったクリックやキーの処理も、現在の一覧に属する行か送信直前に照合し、再開を送らない。遅れて届いた古い一覧やエラーも破棄する。現行の接続では履歴操作は同時に一件までとし、検索条件が変更された場合は最後の条件を送って得た結果だけを採用する。結果は型と上限を検証して文字として描画し、空・部分・失敗を区別する。現在の端末が無ければ再開は出さず、一覧とWebの検索を使える状態を保つ。
2. 利用者が行を明示的に再開するとき、最新の認証・物理WS、操作の基準となる現在workspace/pane/run、表示で観測しているPJとその変更世代、選択行の種類と完全な記録IDを採取する。保留を同期的に確保し、送信直前に組を再照合する。待機中の保留や一覧の検索から開始を自動で作らない。公開の再開要求には現行の5項目だけを送り、PJの物理的実体や世代は既存サーバーに検証させる。送信は一回の `agent_resume` に集約する。別途の分割要求とbusy時の自動再試行は行わない。
3. 送信前の無効化は未送信とし、明示拒否では記録や対象の消失、世代の変更、処理枠、起動失敗などの既存理由を表示する。送信後の物理切断、応答期限・応答検証の失敗では結果不明とする。旧世代の応答や、操作開始後に基準・PJ・画面の選択が変わった応答を移動指示に使わない。確定前の失効はサーバーが起動を拒否し、構造の保存済みペインが停止状態で残る場合は既存の構成で確認できる。確定後に応答を失った場合は、現在の端末構成を再取得して利用者が確認できる状態に戻す。その操作の子を見た目や名前から推定せず、照会・再接続・再表示で再開要求を再送しない。
4. 成功応答を受理するときに子の4IDを検証し、基準と同じworkspaceで、元とは別のpaneとrunであることを照合する。応答の受理時、構成・購読を待つ途中、子の選択・描画直前と通常入力の有効化直前に、PJと基準run、履歴画面の寿命、認証と物理WS、利用者の選択世代が開始時の組に一致するかを再確認する。今回の移動に伴う内部の画面遷移は同じ操作に所属させ、新しい利用者操作から区別する。構成に子のworkspace・tab・pane・runの組が現れ、現在の購読と描画が成立した場合だけ子へ移動する。途中でいずれかの条件が変われば移動を失効させ、古い子へフォーカスや入力を渡さず、利用者の現在選択または既存の復帰経路を保つ。子の停止・交代も同じ扱いにする。元ペインの実行を止めたり、利用者が開始後に選んだ別端末を上書きしたりしない。Webではキーボードとフォーカス管理を既存画面に合わせ、端末版は既存のキー隔離と表示復帰を使う。 [Vueでの現在の子の確認](../../../web/src/components/WorkspaceSession.vue#L709) [TUIでの再購読と選択](../../../crates/tui/src/view/tab/agent_fork.rs#L420)

## 結合検証と出所

隔離した状態・ポート・通常のエンジン記録のディレクトリを持つ配布サーバーを別作業フォルダで起動する。実ユーザーの記録・資格情報や稼働中のサーバーは使わない。生成したClaude CodeとCodexの別々のJSONL、実行引数・cwd・子runを記録して入力を反射するエンジンfixtureを使用する。実Chromiumと内外PTYから通常の入口を操作し、記録cwdと設定PJを分け、PJ無しの場合も確認する。接続の受領喪失は現行WS transportで送信回数と実PTYの起動回数を観測する。 [既存の隔離方法](../../../scripts/smoke_agent_history.py#L21) [PTYでの受入実績](../20261120-native-agent-session-history/test-result.md#t4)

## 受け入れ基準との対応

- AC1: 既存の検索応答を両入口へ結線し、合成した両種の記録から検索条件、部分、空、失敗を観測する。新検索と世代切替直後に描画済みの旧一覧と選択が解除され、旧行の操作と後着応答から再開が送られないことを確認する。Webの検索語・種類とTUIの通常一覧が入力。T1〜T4。
- AC2: 現在の基準workspace/pane/runと選択行を入力に、実際の子の引数、作業場所、run、子の通常入力、元のrunと入力を実PTYで照合する。T1〜T4。
- AC3: 接続・基準run・PJの交代と記録の差し替え、確定前後の応答喪失を分ける。確定後に応答を遮断し、再接続後の追加要求と追加起動が0であることを観測する。別の試験で成功応答を先に受理させ、子の構成反映より前に世代または利用者の選択を変更し、その後に構成を反映しても子への移動が0であることを確認する。送信後に画面を閉じた場合も追加起動が0であることを観測する。負の対照では隔離したクライアントで応答受理後の移動失効を外し、同じ観測が誤移動を捉えることを確認する。T1〜T4。
- AC-I1: 配布Webと通常TUIの開閉と、現在の基準端末が無い状態での一覧・再開不可を観測する。T2〜T4。
- AC-I2: 一件を明示選択し、送信前の取消と同じ操作の連打を実接続で数える。T2〜T4。
- AC-I3: 実Chromiumと外側PTYのキーから検索・選択・閉鎖を操作する。T2〜T4。
- AC-I4: 現在の子runへの移動、元への復帰、操作後に変更した利用者の選択の保持を観測する。T2〜T4。
- AC-I5: 履歴の操作キーを実PTYが受け取らず、復帰後の通常キーは届くことを観測する。T2〜T4。
