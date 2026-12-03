# 判断の記録

## D1: 利用者の操作単位とfull/autonomous

- 背景: 親移行のT9.03.notification-historyが未受入。利用者は全移行の自律継続と、作業を細分化しすぎない方針を指定した。
- 決定: 現機器の通常TUIで作業先をまたいで未処理通知を見つけ、元の有効な実行へ戻る一連の操作を一つのfull/autonomous workにする。サーバー・型・TUI・実PTY受入を同workに置く。
- 理由・代替案: 状態・購読・失効・入力先に関わるためlightに該当しない。固定TSのdocs/tui-parity.md H29e/fとNotificationList.tsは未処理の一覧であり、別の監査履歴DBを新設する根拠はない。rootが元コードを直読して確認した。
- 影響: 上流Sol medium、実装・テスト等Terra medium。rootが工程記録・一次照合・実行・検証・Gitを所有し、独立点検を通す。台帳は証拠に合う範囲だけ更新。既存のworkspace内表示は回帰対象。初回移行・TS互換処理を含めない。

## D2: 現在通知の全64件と既存の管理資格を使う

- 背景: rootの一次照合でdomain::validate::snapshotが全workspaceのペイン総数を64に制限すると確認した。state_readを使う通常管理資格は既に全構成を参照できる。
- 決定: 一覧の表示中だけ同管理WSに横断購読を一つ所有させる。最大64件を全取得し、既存workspace購読・共有Decisions・入力復帰を維持する。サーバーは既存の通常管理資格とactorなしを確認し、UIは既存のlocal通常起動の条件を使う。
- 理由・代替案: 独自の履歴DB、workspace数だけのWS、常時pollingや新しいHTTPルーター印は不要。Enterによる自動対応済みは導入せず、Rustの明示d/rを保ちDeleteを対応済みにする。
- 影響: on-demand横断世代の所有と解除、古い候補の送信直前失効、全64件の上限を検証する。切断時に現在入力先を誤らず復帰する。

## D3: architectureの独立工程とsubtask分割を省く

- 背景: designの前提とAPIを具体化し、protocol4.5の4条件を照合した。
- 決定: 既存通知owner・proof・Decisions・描画後確認を維持し、新しい依存方向や責務移動を作らないため、designから3taskの計画へ進む。
- 理由・代替案: 追加RPCは既存LiveNoticeの同型全体像と開始・解除であり、既存パターンの再利用に収まる。設計の不足を別文書で再記述するより、designの契約と独立点検で確定する。単独の製品操作を別workへ細分化しない。
- 影響: protocol/server、TUIの一覧と復帰、結合受入の3件。重要な前2taskを点検し、crossと独立最終reviewを通す。

## D4: 購読イベントと初回応答の相関を区別

- 背景: design独立点検R1で、変更イベントに要求IDが無いのに全応答を要求IDで照合する文があると指摘された。
- 決定: 初回応答・解除応答は要求IDに加え物理接続世代とwatch IDで照合し、変更イベントは物理接続世代・watch ID・単調revisionで照合する。
- 理由・代替案: 既存の要求/イベントの形を保ち、不要なイベント用要求IDを導入しない。
- 影響: designへ最小修正後、独立点検R2を通す。

## D5: 表示した対象IDの読み分けを維持

- 背景: rootのT2一次点検で、選択詳細が全3種類7文字に固定されており、PJの8文字表示およびdesignの衝突時の識別を満たさないと確認した。
- 決定: 所属・タブ・ペインIDは最低8文字、同種の別UUIDと衝突する場合は一意になるまで延長する。詳細を複数行に表示し、必要な識別情報が端末幅に収まらない場合は確定を無効にする。24列/6行という最小条件は維持する。
- 理由・代替案: 名前・位置や衝突した短縮IDで利用者に誤選択させない。独自の省略IDを新しいentityIDとして導入しない。
- 影響: 詳細のための行とページ送りを合わせて調整し、衝突・狭幅・完全に表示済みの場合の確定を単体と実TTYで検証する。

## D6: 解除応答の対象一致を確かめる

- 背景: rootのT2一次点検で、解除の相関IDは保持するが結果のwatch IDと形を検査せず捨てる実装を確認した。これはdesignの解除応答照合に足りない。
- 決定: 保存している解除意図とexactなSelectionの応答を照合し、不正・対象不一致・エラーは接続を継続せず破棄して所有を回収する。古い正常な解除応答では新しい購読を変えない。
- 理由・代替案: 画面だけ閉じてサーバーの購読所有が残る不明状態を成功と取り違えない。解除応答を無条件に信用しない。
- 影響: replyの結果を受信処理へ伝え、接続終了経路へ接続する。正常な古い応答、不一致、不正な形と失敗を単体で確認する。

## D7: 通常TUIのUnix接続の障害試験に既存LocalTapを再利用

- 背景: 通常TUIのlocal_terminal_sessionはブラウザーとは別の実資格であり、TCP relay/exampleの失効だけを横断一覧の受入とすることはできない。rootが `bridge/local_tui.rs::{attach,issue_session}`、`auth/worker.rs::logout`、`protocol/local_tui.rs::Bootstrap` を一次照合し、上流Sol mediumでも方針を点検した。
- 決定: 既存 `scripts/smoke_terminal_agent_fork.py::{LocalTap,LocalTapHandler}` のprivate proxy rootと同UID Unix中継、実発行資格のlease、既存ManagementHandlerのWS gateを再利用する。元の実server stateを変えず、別のprivate proxy_state/bridge.jsonはfixtureとしてだけ生成する。直接の通常バイナリによる基本操作は別に検証済み。
- 理由・代替案: 新しいnetns代理、strace、LD_PRELOADや製品flagを導入する必要がない。ネットワーク名前空間で同名abstract socketを分離できることは一次資料とprivate実験で確認したが、既存のprivate proxy rootを利用できるため採用しない。中継の実peerはproxyであり、直結したTUI PIDの証明とはしない。
- 影響: op1 leaseは管理WSの物理切断と分けて維持する。Bootstrapは `[1,address_len] + address + 43byte session` を実serverから中継し、そのfixture資格はprivate memoryだけで取り扱う。資格失効はその資格で実logout、physical reconnectはop2の対象WSだけ、保留はTUIが受ける実frameへ行う。送信前のサーバー証明はT1のインプロセス試験と区別する。T3でこの既存アンカーの追加探索が必要だったためcodingのunplanned_lookupsを1件とする。

## デバッグ D1: test_defect / retry（coding round 1・2026-12-03T18:03:58Z）
- 根本原因: 第二の実PTYの未排出による書込期限2.2秒超過が有力。TerminalIoはerrnoを集約しログだけでは断定不可。独立PTYと正しいviewer PIDを確認した。
- 修正方針: 各PTYの読み手を一つに保ち操作対象でない側を継続排出し、thread例外を親へ伝搬する。製品sourceを変更しない。
- 確認方法: 同じ固定通常ペアでmembership実PTY試験を再実行し、実move・選択解除・同run/PID入力を確認する。
- 確度: medium
- 次の行動: retry
