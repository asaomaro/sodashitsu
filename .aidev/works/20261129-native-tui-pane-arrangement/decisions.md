# 決定記録

## D1: 同一tab内の配置調整をfull/autonomousの利用フローにまとめる

- 背景: 個別pane改名・終了をmainへ統合済み（bbf449d2）。残る個別pane配置を、細かなAPIや画面部品ごとのworkに分けず、利用者が配置を調整して同runへ戻る単位で進める。
- 決定: 同tabの入替え・境界比率調整・既存paneの辺への移動・確認付き置換を一つのworkとする。状態・保存・プロトコルと入力権限が関わるためfullを選び、利用者の継続指示に従いautonomousで進める。別tab/workspaceへの移動は独立した次の利用フローに残す。
- 理由 / 代替案: 基礎データ・更新証明・表示復帰を共有する操作をまとめ、同じ結合試験を小さなworkごとに繰り返さない。実装/試験はwork内のtaskで分ける。
- 影響: 上流はSol medium、実装・試験・独立点検はTerra medium。rootが一次source/依存照合、検証、記録とGitを所有する。T9.02.pane-management 1/36は全残範囲が受け入れられるまで加算しない。

## D2: 元実装の構造操作を直読し、既存domain経路へ移す

- 背景: rootが固定TSのSessionModel/SessionService/TuiDispatcher/pane RPC/LayoutTreeと現RustのEditを直読した。比率変更はRustに既存だがswap/edge move/replaceのEditはまだ無い。
- 決定: 形の変更はTSの既存木操作とfocusの順序を出発点にし、PTYの生成・回収・保存は現Rust domain/actorを使う。旧版救済や互換処理は持ち込まない。具体キー/対象選択/zoom中の扱いとapp/view保護はresearchで現物を確認して仕様化する。
- 理由 / 代替案: 要件だけから別の木操作を発明しない。同じUUID/run/PIDを保つことを、実状態と実PTYで検証する。
- 影響: TSの方向resizeは直近親split・同軸限定・a側比率への増減・0.05〜0.95clamp、置換はswap→target除去・zoom解除・sourceへのfocusという根拠をresearchへ継承する。別tab移動にはworktree制約と親削除があるため次の独立フローで扱う。

## D3: 開始時の観測と予定した分割IDを保ち、再送せず結果を照合する

- 背景: 相手選択後に初めて全slotを観測すると、選択中の非表示run交代を取り逃す。辺移動の計画を再実行する際に新しいUUIDを生成すると、予定した木を同定できなくなる（research F10/F16）。
- 決定: 操作開始時の構成・全元slot・保存focusを後続の準備／適用へ束縛し、辺移動の分割UUIDを準備応答から適用・結果不明の照合まで同じ値に保つ。更新は一度だけ送信する。ラベルを変更しない配置操作では、元のラベルも観測に含める。
- 理由 / 代替案: 可視runだけの照合、選択後の初期観測、候補接続で元runを書き換える方式を採らない。サーバー側の期限付き操作台帳は、既存の観測と決定的な再計画で足りる限り追加しない。具体的な契約をdesignで固定する。

## D4: 境界調整は確定までローカルの予定値に留める

- 背景: TSのResizeModeはキーごとに更新しEscでも保存結果が残るが、今回のAC-I1は未確定操作の破棄を求める。
- 決定: 直近親・軸・増減方向・0.05刻みと0.05〜0.95の限界は既存TSの木操作を採り、TUIは確定まで予定値を編集する。取消は保存しない。
- 理由 / 代替案: TSの即時保存UIをそのまま移植して取消後に逆操作を送る方式は、途中の競合と復元を増やす。既存RustのResizeSplitと保存所有を再利用し、確定した比率を一度適用する。

## D5: design点検R1の「全元run」の読み違いを明確化する

- 生の返却はmust1件（design:66/78/116）。停止／拡大による非表示の「元run」を開始元ペイン一件のrunと解した指摘だった。AC5で対象とするのは同じタブで操作前から存在する全runであり、開始元が可視である条件との技術的矛盾はない。
- 根拠: requirements AC5とresearch F10、designのslot全件表。記録件数は返却どおり保持し、文書に用語定義と「別ペインの非表示run」の検証入力を明記する。独立R2で明確化後を再点検する。rootが既存通信10秒・復帰20秒の実物も照合し、期限の節を補った。

## D6: design点検R2のPID観測元を明記する

- 生の返却はmust1件（designの確認画面仕様／AC4）。確認画面の相手UUIDとfixtureが照合するPIDを一続きに書いたため、画面がPIDを表示する意味に読めた。仕様にPID表示を追加せず、AC4をUUIDに対応するstatus取得と明記した。R1のrun定義には再指摘なし。
- doccheckは既定2回の上限に達したため3巡目を繰り返さない。技術的な未確定事項はなく、rootが修正文と本文の一致を確認した。architecture/tasksおよび最後の独立reviewへこの観測境界を引き継ぐ。

## D7: domain内部moduleの公開入口をT1へ補足する

- T1準備中に `operations` がprivate moduleで、辺型と直近親helperをサーバーから使うには `crates/domain/src/lib.rs` の再公開が必要と確認した。APIの計画範囲は変えず、対象アンカーに公開入口を補足した（unplanned_lookups=1として記録）。
- rootの最初のdomain関連release no-runビルドは成功。新規試験とwire/actorはまだ未実装でありT1の受入を意味しない。fmt差分はrootの `cargo fmt` で整形した。実装準備はこの後も同じT1内で続ける。

## D8: statelessな証明に元の編集接続IDを含める

- T1初稿の型具体化で、plan hashだけのgrant束縛ではBeginの証明を別接続でPrepareできると確認した。rootと実装担当が照合し、Witnessに必須のnon-nil `edit_connection_id` を足し、観測hashとbefore/afterに保持する。
- Beginが元IDを付け、Prepare/Applyは現在grantとの同一性を検査する。候補WSのVerifyは現在のlive認証を使い、期待する元IDからhashを再計算するので別接続で照合できる。これは署名や新しい権限を発行する仕組みではなく、既存の状態比較と認証の元接続を明示するもの。サーバー側の編集台帳・TTLは追加しない。
- design/architectureの型記述を具体化し、T1の別grant試験とT2のbefore/after分類に引き継ぐ。機能範囲・利用者の操作・AC・タスク数は変えない。

## D9: 実装途中は型診断を優先し、リンクを行う検証をまとめる

- 最初のserver release libテストbinary生成に601.93秒かかった。実試験は新旧16ケースで約5.3秒だったため、途中の細かな変更ごとにno-runを繰り返すとビルド待ちが支配する。
- 未完成な試験の型診断は既存release targetの `cargo check --release --locked --tests` を優先し、T1の境界試験をまとめてから実行binaryを作る。既存release profileは変更せず、新targetやdebugは増やさない。固定済みbinaryで同じ試験を再実行する場合はビルドし直さない。
- ビルド中にコンパイル対象ソースを編集しない。実装担当は読み取りとprivate Markdownのコード案準備だけを行い、主担当がビルド・関連試験を終えてから実ソースへ適用する。

## D10: T2の作業単位を保ち、接続を段階的に実装する

- T2の最初の実装準備はHTTP分類とScreen構築までで停止し、UIとgateが未接続であると明示された。完成品として受け入れず、T2のチェックを未完了のまま維持する。
- 既存の入力・復帰経路をSol mediumで再読して接続計画を具体化し、Terra mediumで通信／候補照合、入力／画面、描画／ACK後のgateを同じT2内で積み上げる。aidevのタスク／workは分割しない。
- 編集と実ビルドの境界を維持し、rootが各段の型診断と最後の利用フローを検証する。途中の層だけの合格をTUI機能の受入として計上しない。

## D11: 元画面の準備完了と、候補の構造照合を分ける

- T2の通信層初稿で、rootが開始時に求めた `is_settled` を候補の照合でも同じ関数経由で要求していた。既存 `open_tab` は未描画・未ACKのsubscriptionsを作って返すため、この共用では候補表示前に必ず拒否される。
- rootが `connection/tab.rs::open_tab/targets/is_settled` と旧 `verify_pane_proof` を直読して確認した。構造・scope・run・入力先を計算する内部処理を分け、元画面採取だけ準備完了を要求する。候補比較は描画前にも許し、描画とACKの証明はViewerの最後のgateで必須にする。
- 未描画candidateの構造照合が成功しても入力開始の条件は満たさないこと、元画面採取は拒否すること、同じUUIDの別runは拒否することを試験する。修正前の呼出しへ戻す実負対照も、T2の検証で行う。

## D12: 描画待ちでも貼り付けの境界を追跡する

- T2の結合初稿をrootが読み、配置pending中の `handle_normal_outer` が生byteをdecoderへ渡さず破棄する経路を確認した。この間に開始したbracketed pasteを認識できず、gate解除後に到着する続きが通常入力として送られる可能性がある。
- 入力の資格は停止したまま、pending中もdecoderへbyteと期限イベントを渡し、生成したactionを破棄する。貼り付けの開始から終端までを追跡し、次の新しい通常入力だけを許す。
- actual Viewerのpending・描画ACK・入力再開を通す回帰試験と、この分岐だけを初稿へ戻す実負対照をT2で実施する。最終Verifyと最終描画が済むまでpendingを保持する方針、ACとタスク数は変えない。

## D13: 配置の復帰待ち中も終了キーを通す

- rootがT2正例と独立点検後にpendingの入力処理を再読し、貼り付け境界を追うためのaction破棄で `Ctrl+B q` まで捨てていたと確認した。OSの終了signalは通るが、通常の終了キーは描画待ち中に効かない。
- decoderの結果からQuitだけを通し、他のactionは破棄する。貼り付けの中の同じbyte列はdecoderが内容として扱うので終了させない。actual Viewerで単一read・分割readと貼り付けを区別する試験を加える。
- 機能・AC・タスク数は変更しない。T2最終の限定修正として関連試験、実負対照、修正差分の独立点検を通してから受け入れる。
