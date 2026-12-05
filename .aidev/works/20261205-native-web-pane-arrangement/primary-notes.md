# 一次照合 — 同tabのWebペイン配置
rootは固定TS HEAD176b20258b2082fa92b70abebc07e08e3023caefをread-only直読済。
- packages/web/src/actions/ActionDispatcher.ts:swapWithFocused / movePaneToEdge / replacePaneWithDrag / sendReplacePane / confirmReplacePane (概ね983–1046)。同tab任意swap、peer辺4方向move、中央replace。Replaceはtarget.busyならconfirm、source survives/target actually closes。busy確認の欠落を直した履歴コメントあり。旧の応答無視/optimistic focusをそのままNative不明結果に持ち込まない。
- packages/server/src/surface/methods/pane.ts:87–123 → SessionService.swapPaneWith/moveToEdge/replacePane。
- SessionModel.ts:swapPaneWith1072/swap Layoutは2位置交換→focus source。moveToEdge1090はsource除去後target辺へ新UUIDsplit挿入、同tab/別pane/virtual排除。replacePane1114はswap→target除去、source生存、target付属views除去、zoom解除、sourceへfocus、successor hint source。
- SessionService.ts:swapPaneWith1224/moveToEdge1238 はlayout配信+persist、replacePane1254はtarget terminals.dispose/close successor hint→layout配信+persist。
Native panes/pane_arrangement.rs既存APIにはSwap/MoveEdge/ReplaceがありTUI受入済み（20261129-native-tui-pane-arrangement）。通常Web未対応か、利用入口とaccepted領域をcurrent repoで確認してからwork化。ResizeはVue既存通常操作があるので再発明しない。新canonical screen read（current transfer work）を再利用できるかresearchで確認。別tab移動はmain26055253へ受入済み。この同tab配置を新workとして開始した。

## Native現物（root直読、main26055253）
- `web/src`/`web/tests`をarrange-pane/move_to_edge/swap_with/replace_pane/swapPanes/arrangePane検索し、操作入口なし。既存比率調整はdocs/web.mdとPaneLayoutの通常操作で受入済み。
- `crates/server/src/runtime/http.rs::router` はmove-paneとそのscreen readのみ通常Webへ登録。arrange-paneはlocal_terminal_routerのみ。receive_bodyには既存128KiBのarrange path上限がある。
- `http/pane_arrangement.rs::manage` はnormal cookieとsoda-connection-idでgrant取得、JSONを読む。`panes/pane_arrangement.rs::arrangement_inner` はgrant.checkとPrepare/Applyの編集ID一致を検査。transferと異なり明示is_normal_for検査はないので、通常Web公開に必要な権限境界を設計で揃える（既存のremote exploitを主張するものではない）。
- `panes/pane_arrangement.rs::screen,witness,arrangement_inner,arrangement_plan`: Begin source/peersはlayoutの葉の順（tab.panesの登録順とは別）。source以外の端末peerを稼働/可視状態付きで返す。beforeをPrepare/Applyで再計算、変更計画/予約split UUID/Afterを照合し一度だけ既存apply_change_reportへ渡す。Swap/MoveEdgeはremovedなし、Replaceは相手だけremoved。VerifyはBefore/After witnessをそのまま照合し、編集IDは旧ownerのまま新正常接続で照合可能。
- `domain::Edit::SwapPanes/MovePaneToEdge/ReplacePane` の既存処理を呼び、置換は相手slotのみ回収、source実行は保持。TUI受入workのstate approved全工程/最終0指摘を確認。元の拡大はSwap/MoveEdgeで保持、Replaceで解除（既存design参照）。
- `bridge/local_tui/tests/pane_arrangement.rs::private_arrangement_plan_binds_grant_and_preserves_runs` は最後（476行付近）に通常Web NOT_FOUND期待を含む。公開後はこの期待も同taskで更新する。直前のstopped_applied.after.screenは現行、古い初期screenはstaleなので単にstatusだけを変えて曖昧なfixtureにしない。現行screenでnormal Web Beginを確認する案がある。
- 前work `20261204-native-web-pane-transfer` でnormal Web atomic screen、captureの構造比較、normal WS UUID/epochのHTTP、1件保持/同期予約、Modal初期/confirm/完了focusを受入。現物を再利用する。focus修正の旧binary実RED→正式GREENとfresh最終reviewR1/R2を参照。

## UI一次規範（root前workで直読済み）
[WAI-ARIA APG modal](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) は内部focus・Tab循環・Escape・可視のclose・起点または次作業への復帰。[MDN dialog](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/dialog) はshowModalと背景inert、閉鎖とsubmitの区別。今回も同じ通常modalパターンを使う。source/target確認はTSの参考、旧互換のレスポンス無視・楽観的focusは移植しない。
