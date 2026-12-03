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
