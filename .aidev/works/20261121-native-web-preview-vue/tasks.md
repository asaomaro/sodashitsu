# タスク · Vueで手動ヘルパーのWebプレビューを開く

既存のループバック認可と管理レーンを使う。実応答の証明、現行offerへの結線、Vueの操作、実ブラウザーでの確認を同じworkに置く。

- [x] T1 · 認可と実アプリの読取りを同一ナビゲーションに結び付ける。
      対象: `crates/sodactl/src/web_preview/{gateway.rs,gateway/access.rs,gateway/transport.rs}` / 調査 R2
      依存: なし
      AC: AC1, AC2
      完全一致の親とiframeで認可信号とUUIDを交換し、同じOriginのリダイレクト後もUUIDを保持する。上流に予約Refererを送らず、2xxと上流本文終端と物理送出の3条件を揃えて記録する。502、本文の中断、204・205、SSE、副資源の2xx、別Originリダイレクトでは報告せず、対象iframeの正常終了だけを報告する。別Window、期限、ヘルパー終了も独立点検する。
- [x] T2 · 読取り状況の閉じた管理RPCと、案件別の報告を結線する。
      対象: `crates/protocol/src/web_preview/offers.rs`、`runtime/panes/preview/preparations/offers_state.rs`、`runtime/ws/preview.rs`、`crates/sodactl/src/web_preview/helper/session.rs` / 調査 R3
      依存: T1
      AC: AC2, AC3, AC4
      `preview_view_readiness` と `preview_helper_readiness` で一つの現行UUIDを照合する。正しい接続と候補の世代、誤UUID、別役割、期限切れ、現行UUIDを登録した後の読取り完了前の受理拒否と、同じUUIDで完了した後の受理、繰返し、報告枠の回収と通常・Bの送出境界を独立点検する。
- [x] T3 · Vueの管理クライアントに、現行対象で使える型と後始末を追加する。
      対象: `web/src/client.ts::previewViewerControl` と閉じた入力・結果型（新規） / 調査 R1、R3
      依存: T2
      AC: AC1, AC2, AC3
      候補一覧・登録・準備・取得・読取り状況・受理・取消を既存の接続に揃える。1項目ずつ誤った応答、期限の等号、old epochの応答、送信前のscope変更とキャンセルを独立点検する。
- [ ] T4 · Vueの実画面と管理ページのCSPに表示を結線する。
      対象: `web/src/components/PreviewViewer.vue`、`WorkspaceSession.vue::openPreview`、`runtime/assets.rs::serve_fixed` / 調査 R1、R4
      依存: T1, T3
      AC: AC1, AC2, AC3, AC4
      候補の登録と選択・開く・閉じる操作を追加する。現行のiframeの認可・ロード・同じUUIDの読取りを揃え、先に受理しない。非表示から復帰して同じiframeを使う。他のHTMLのCSP、別Origin・別Window、ネットワーク権限拒否時のUIと後始末を独立点検する。Vueの配布アセットを再生成する。
- [ ] T5 · 実管理Vue・Chromiumと実OpenSSHで表示を観測する。
      対象: `web/tests/machine-preview-helper.spec.ts`、`web/tests/preview-gateway-browser.mjs`、`scripts/smoke` / 調査 R5
      依存: T2, T3, T4
      AC: AC1, AC2, AC3, AC4
      実PTYの候補、通常のCLI、Vueの「開く」で開始する。204だけ、現在502と別iframe 2xx、現在2xxのDOMなら受理の順序を試す。管理サイトのループバック拒否で表示案内と接続・受理なしを観測する。非表示から戻した同じiframeと上流アプリWSで新しいデータを確認し、明示的な閉鎖で該当するソケットが終わることも観測する。Bだけを実SSH切断し、Bのiframe・上流を回収し、同じAのアプリ・ペイン・run・端末WSを維持する。横断点検に含める。
