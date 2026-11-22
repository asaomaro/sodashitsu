# タスク · Linux WebViewの画像ペースト

入力範囲とネイティブの取得・終了を独立点検する。画面と起動確認を横断と最終点検で照合する。

- [x] T1 · Vueの現在の入力範囲に画像結果待ちを接続する。
      対象: `web/src/clipboard-image.ts`、`web/src/components/TerminalPane.vue`
      依存: なし
      AC: AC1, AC2, AC3
      既存のpane/run/接続・フォーカスで画像開始を受理し、同じUUIDが現在有効なときだけ結果を使う。

- [x] T2 · GTKに明示操作と取消可能なローカル読み取りを置く。
      対象: `crates/desktop-assistant` のWebView専用バイナリ・機能
      依存: T1
      AC: AC1, AC2, AC3
      指定されたトップレベルページの入力だけに開始と結果を連携し、既存の取得を再利用し、窓の閉鎖で回収する。

- [x] T3 · 実X11と実WebKitの画像操作を観測する。
      対象: 起動確認用スクリプト、操作文書、既存のブラウザとTUIのテスト
      依存: T2
      AC: AC1, AC2, AC3
      4形式、通常キー、失効と無効入力、ヘルパーの終了を隔離試験で確認する。
