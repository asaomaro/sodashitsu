# 決定記録

## D1: 作業状態から会話へ戻る利用単位をfullで進める

- 背景: 静的立ち絵の次の未受入段階を進める。ユーザーは細分化を避け、自律継続と工程別モデルを指定している。
- 決定: 状態読取り・浮遊描画・移動/操作・会話起動・結合検証を一つのworkにまとめる。状態と子の所有、フォーカスを変更するためfull。
- 理由 / 代替案: 素材/音声/全設定まで広げず、同梱素材による現在担当の表示に集中する。既存TSロジックは一次読解して再利用可能な判断を拾い、旧形式は持ち込まない。
- 影響: rootはゲート/実行/一次照合、上流はSol medium、実装/点検はTerra medium。受入までは固定進捗を増やさない。

## D2: 状態の区別を受入条件へ明記する

- 背景: requirements独立点検R1で機能要件の状態列挙がACへ完全に現れていなかった（should1）。
- 決定: AC1に担当なし/起動中/入力不可、AC3に接続中/通信断/認証必要の読める区別を明記。
- 理由 / 代替案: 別タスクや対象を増やさず、既存の要求の検証対象を明確にする。
- 影響: 要件の範囲不変。R2で文書内部の整合を再点検する。

## D3: 正常な状態不明と照会の失敗を通知型で分ける

- 背景: T1の独立点検R1 must1。Observationだけでは正常Unknown/ChangedとRPCエラーを区別できず、GTKの会話起動条件を渡せない。
- 決定: Updateに正常authenticated GETの確認を追加し、エラーと接続変化で解除する。操作票や変更APIは渡さない。Socketのcall本体は維持し、getと既存callはframe/welcome/入力限度を共有する。
- 理由 / 代替案: 表示ラベルに権限の意味を兼ねさせず、接続世代と確認を一緒に伝える。旧productionのまま実行可能な公開Updateの比較試験で不足を検出する。
- 影響: T2の会話起動は最新Update.get_succeededも確認する。回帰対照はコンパイル失敗やstubを使わず、実v1 productと同じテストのassert_ne失敗を観測。

## D4: monitor切替の購読・素材fit・配置をまとめて判断する

- 背景: T2の独立点検R1は位置だけの変更で購読が古いこと、R2は購読だけを直しても小さい移動先で素材fitが古いことを指摘。
- 決定: 位置だけのconfigureで新monitorの購読を更新し、monitor変更時は新workareaに合わせて素材寸法を再評価する。同monitorの通常dragでは位置を強制しない。実sizeが変わったら最新領域へ配置を補正する。
- 理由 / 代替案: 全configureで常に旧座標へ戻す実装を避け、必要な境界だけを更新する。XvfbはGDK複数monitorを生成できなかったため、純粋な実production判断の回帰と単一monitor/workareaの実GTKを併用し、実複数monitorの受入を主張しない。
- 影響: T2点検2round上限に従いR3を作らず、修正と対照・実GTKの後はcross/fresh finalに委ねる。

## デバッグ D1: logic / retry（coding round 1・2026-12-03T12:00:27Z）
- 根本原因: 初回configure内でplaceを二度呼び、positionedを要求時に確定するため、WM反映前の中央座標から二度目のmoveを発行できる。mapからのidleもWM map完了を保証しない。
- 修正方針: map-eventを起点にfit後の実size確定から初期目標を一度要求し、WM反映前の古いconfigureからgeneric clamp/moveを発行しない。初期配置と通常configureを排他にする。
- 確認方法: 固定した通常GTKの実Openbox/xcompmgr診断で右下座標、移動取消、小workareaとfocusを観測。同じ旧通常候補のassertion失敗と同一修正済み候補の再成功を行う。
- 確度: medium
- 次の行動: retry

## D5: WM最小化と復元をGTKの論理hideから分ける

- 背景: T3の通常配布候補実画面で、最小化から背景復元したportraitが会話窓からfocusを奪った。widget::unmapは実WM最小化と同じ通知ではない。
- 決定: 実windowのmap/unmapまたはwindow-stateで可視性とanimation所有を更新し、X11では背景復元が以前の入力時刻を新規活性化として扱わないようにする。
- 理由 / 代替案: 初回focus_on_mapだけでは入力後のWM user-timeを初期化できないことをGTK一次ソースで確認した。起きた後にfocusを他窓へ戻す方法は採らない。
- 影響: T2後修正として同じworkに含め、旧通常v6での同条件負対照・固定正例replayとcross/fresh finalで点検する。

## デバッグ D2: test_defect / retry（coding round 2・2026-12-03T12:30:03Z）
- 根本原因: T3は最小化中のXMapWindowを背景再表示として扱ったが、実Openbox3.6.1のMapRequestはiconic clientをuser=TRUEでactivateする。復元時focus移動はWMの明示選択と背景更新を混ぜたテスト欠陥。初回非活性と状態/接続更新の非活性を独立観測する必要がある。
- 修正方針: 新しい実装contextでWMキーによる明示復元と、別窓選択中の初回/状態/切断復帰focusを分離。対象XID/PIDとAT-SPI focusをpoll。未実証のuser-time workaroundは除外し、map/unmap所有は別条件で検証。
- 確認方法: 通常配布候補・実Openbox・GTK・PTYで明示WM選択後の可用性、背景更新時のfocus保持、hidden時の停止/復元を実観測する。
- 確度: high
- 次の行動: retry

## D6: D5のfocus不具合判断を訂正し、WM選択と背景更新を分離する

- 背景: v7でも同じfocus assertionが失敗し、fresh Solはtest_defectと診断した。rootは実WM版Openbox3.6.1のevent.c1392-1399とclient.c4084-4120を直接確認し、iconic clientへのMapRequestがuser=TRUEのactivate→client_focusになることを確認した。
- 決定: D5でfocus不具合とした判断を訂正する。明示WM復元は選択後の操作可用性、背景更新の非活性は別窓active/focusedを確定した起動・状態変更・切断再接続でそれぞれ観測する。user-time強制0の未実証workaroundは削除する。
- 理由 / 代替案: 製品が要求していないWM活性化を背景表示の失敗と扱うと、正常な利用者選択を阻害する実装を追加してしまう。元のfocus保持要件は維持し、刺激と観測を対応させる。
- 影響: v5/v7失敗はテストの分類誤りとして生出力を維持し、製品回帰負対照には数えない。native map/unmapによる可視性の管理は独立した受入で点検する。Debug D2 retryは新しいTerra実装contextへ委譲した。

## D7: 通信と独立した低頻度の作業領域確認を追加する

- 背景: 取得できる実workareaが変わってもGTKのmonitor workarea notifyだけではportraitが再fitせず、通常候補v9でSMALL_WORKAREA_FITを再現した。
- 決定: 可視窓のworkareaを低頻度のGTKローカルsourceで照合し、座標/寸法が変わった時だけ既存fit/clampへ渡す。状態監視の応答やアニメーションtickには結び付けず、hidden時はqueryを止め、destroy時にsourceを回収する。
- 理由 / 代替案: GDK getterは現在のWM propertyを読めるが、そのproperty変化をmonitor notifyが常に運ぶ保証はない。raw XEvent filterの独自unsafeを増やすより、既存GLibの有界な低頻度sourceを使う。
- 影響: workarea購読は残し、同一fixtureの旧通常候補失敗と修正通常候補成功・同一正例replayを確認し、source所有と低頻度をcross/fresh finalへ渡す。
