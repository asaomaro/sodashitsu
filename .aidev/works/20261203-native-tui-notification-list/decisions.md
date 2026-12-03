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
