# 決定記録

## D1: ペインの改名・終了・復帰を一つの利用経路として進める

全移行継続の利用者指示に基づきautonomous/full。既存分割・方向選択・拡大を維持し、今回は個別ペインの改名/消去と確認付き終了を完結させる。入替え・比率・跨tab移動は独立したレイアウト編集として残し、このworkだけで台帳の全構造編集を受入へ変えない。TypeScriptとRustの一次照合はroot、上流の独立点検はSol medium、実装準備・内部点検はTerra medium。

## D2: 要件点検R1の3件を補強する

Sol mediumの内部一貫性点検はmust1/should2。改名開始から復帰までの対象/復帰先交代と安全終了をAC4へ、改名と消去それぞれの再起動をAC1へ、相互作用基準をUS1の参照へ追記した。外部source照合の指摘とは扱わない。

## D3: 要件点検R2の2件と上限

R2 should2。AC-I4を取消後と更新完了/応答喪失後に分け、既存の同runと入力権限の再照合、必要な描画・ACK、親tab/workspace消失時と資源残存ゼロ時を区別して明記した。doccheck上限2回のためR3を作らず、これらの補強と復帰情報の寿命をdesignおよび最終レビューで引き継ぐ。ユーザーの方針判断を必要とする残件はない。

## D4: pane管理の最終verifyまで既存描画から入力を開かせない

rootが `display_tab→redraw/finish_switch` と `resume_input` の実物を照合した。表示関数内にも入力再開があるため、後からverifyするだけでは順序が逆転する。局所pane_management_pending gateをresume_inputに加え、管理中の既存再開経路を閉じ、最終照合が通ったときだけ解除する。既存machine_pendingの規範に沿い、汎用の新状態基盤は追加しない。

## D5: 設計点検R1の6件を型と復帰規則へ反映する

独立Sol mediumの内部点検はmust4/should2。beforeが指す元表示、改名各経路のwitness/ラベル値、Return無しと証明不能Returnの区別、候補無しの非最終と最終空状態の区別を型と条件で定める。開始global focusと対象無し読み取り接続のgrantの出所を明記し、新入力の制御文字/サイズ検査をtrim前に置く。主担当が TabConnection::management_snapshot_focus、Endpoint::read_tab_state、HTTP本文/handler両方の504、STATUS_BYTES=8192の実物を直読して確認した。設計作成Solへ局所修正を依頼し、修正後R2へ進む。

## D6: 既存管理の504分類とworkspace読取り上限を併せて修正する

新しいpane契約を照合する過程でF17の2件をrootが実物で発見した。HTTP504は受付後にも発生するため旧tab/workspaceの受付拒否分類をUnknownへ修正する。workspaceは16 KiBの正当な明示名を返せるのに受信上限8 KiBであり、専用128 KiBの上限で読む。通常statusは現行8 KiBのまま。新paneの同じTUI境界で小さく直し、実クライアントの上限と既存classifierの実負対照で確認する。移行/互換コードではなく、現行機能の修正。

## D7: 設計点検R2の3件と上限

独立R2はmust1/should2。context前で更新要求ゼロの取消/失敗に限り、旧TabRestore・最新state/接続・開始global focus・元Targetの投影/ACKを照合してgate解除できる例外を明記した。その他は最終verify必須。appだけが残るtabは候補無しの非最終安全終了、slot/runsはpane_idの16byte昇順とした。doccheck上限2回のためR3を作らず、局所補強の成立をarchitecture/tasks/codingとfresh finalへ引き継ぐ。通算設計指摘は9（R1 must4/should2、R2 must1/should2）。

## D8: 構造設計点検R1の2件を明確にする

独立SolのR1 should2。正規化済み要求名はTUIが送信前に保持し、actorも独立検証する。応答不明時は保持値でLabelCheckする。before/after共通の観測scope IDと、各時点の実在workspace ID集合を区別し、最後の空確認は後者とcount=0に対して行う。

## D9: 構造設計点検R2の1件と上限

R2 should1。「最後」の空確認はbeforeを含む各時点ではなく、計画済みafterと照合時の最新stateに対する条件へ限定して明記した。beforeには削除対象が存在する。doccheck上限2回、通算should3を記録し、最後の終了条件を実装とfresh finalへ引き継ぐ。

## D10: 作業計画点検R1の2件を明示する

R1 should2。T3の新しい恒久入口を --tui-pane-management、smokeCommands追加と正式外部worktreeコマンドまで指定し、両通常入口を引数なしsodaと絶対state-dir付きsodaの実コマンドで定義した。既存LocalTapの保留はpane_confirmを上流へ送る前のACK未到着であり、ACK自体を保留したとは記録しない。

## D11: T1初稿の主担当点検で証明の順序と結果を補強する

Terraの初稿をrootが全量直読し、(1) 復帰候補の選択がcanonicalなUUID順に引かれていてlayout順と異なる、(2) inspectと成功応答の直前にslot await後のgrant確認がない、(3) witness hashでは対象名を除くため成功時に実際の新名/消失の別照合が必要、(4) 汎用同値比較が両方のserialize失敗を同値にしている、を発見した。独立taskcheckの件数には混ぜず、実装担当へ局所修正と意味のある試験補強を依頼した。rootがfmtを実施した段階で、コンパイル/実行/タスク完了はまだ主張しない。未準備だったcascade/停止/app保護/型境界/grant前後の試験もT1で補う。アンカー内の再読解であり、現時点のunplanned_lookupsは0。

## D12: rootが残る保護・親Returnの試験を補う

T1補強を全量確認した後、rootがview anchorの消去/retargetを拒否し名前消去は許可する純粋plan試験と、workspace消失時の有効な元run Return、blocked/staleで他runへfallbackしない実private試験を追加した。sourceを凍結してから実行へ進める。アンカー内の補強でunplanned_lookups=0を維持。

## D13: T2の型付き比較に必要なtraitを対象へ含める

T1で確定したprotocolデータをTUIが同じ型で厳密比較するため、必要ならDebug/PartialEq/Eq等の純粋なderive追加をT2の対象へ明記した。フィールド・wire形式は不変更とし、actorのふるまいを変更しない。T2着手前の対象の補足であり、タスク数・AC・依存は変更しない。

## D14: F17の超過試験を有効JSONで行う

T2のF17準備をrootが直読し、private超過bodyが不正JSONだと上限を失ってもUnknownになり、上限試験にならない点を修正した。正当な9000byte名のcontextに空白を付けた有効JSONで128KiB+1を作り、capだけを試す。追加の依存API照合としてTokioの実装/既存Unix client fixtureを読み、bind_addrの有無と変換を確認した。codingでの追加探索1件として記録する（ここまでunplanned_lookups=1）。pane本体の実装はまだ未着手でありT2は未完了。

## D15: F17 fixtureの認証形式を直す

初回の実HTTP試験は短い文字列sessionを渡したためlocal_json_postのvalidate_sessionでUnauthorizedになった。失敗生出力を先にtest-resultへ保存し、一次コードが要求する43文字のテスト専用値へ修正した。製品の認証を緩めず、private bodyの比較へ到達する。既知アンカーの呼出先読解なので追加のunplanned_lookupsは増やさない。

## D16: 確認の元readと復帰時の描画状態を保持する

- 背景: T2のroot点検で、decoderがmouse/reportを除くと複合readが単独yに見えること、取消後overlayとACK後の描画witnessを明示的に更新する必要を確認した。
- 決定: Close overlayの元physical readが単独yであることを消費側へ伝え、結果照合前に編集入力を破棄する。最終照合後は通常再描画を通して閲覧・mouse用witnessを発行する。停止paneのReturnは当初表示の選択も保持する。
- 理由 / 代替案: デコード後キー数だけの判定やキー入力だけの復帰では操作全体を保証できない。既存のsuspend_for_switch/redraw/TabRestoreを使い、wireは変更しない。
- 影響: T2内の実装補強で、designの単独確認・入力隔離・証明済み復帰に沿う。scope/進捗重み/タスク分割は変更しない。

## D17: 受付後保存の所有と実TTYの結果不明復帰を対応する試験で照合する

- 背景: 実TTY proxyでHTTP送信前を保留してもactor受付後の保留にはならず、TUI終了後はlease/接続が失効する。HTTP拒否応答や遅延適用を推測して成功と記録するのは誤り。T1には実際の保存を止める既存test-only hookを使ったprivate HTTP試験がある。
- 決定: 受付後の保存継続はT1の保存保留→caller切断→保存完了試験、利用側はT3の適用済みlost200・送信前timeout・ACK前後・再送ゼロ・beforeへ誤復帰しない観測を合わせて確認する。受付後の保存保留を単一の実TTYケースで再現したとは記録しない。
- 理由 / 代替案: 製品へ試験専用の停止APIを足さず、実際に保留できる層と実クライアントを組み合わせる。利用者操作や結果不明契約は変えない。
- 影響: T3試験記述を観測した層へ明確化し、cross/fresh finalでこの組合せとAC対応を点検する。app-only admission fixtureの具体アンカーがresearchで不足していたため探索を1件加算し、coding unplanned_lookupsは計2とする。
