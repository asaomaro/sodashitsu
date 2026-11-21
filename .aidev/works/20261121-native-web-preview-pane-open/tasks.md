# タスク · ペイン内CLIのWebプレビュー起動

型、既存依頼表、ペインソケットとCLI、実ブラウザーの順に結線する。公開プロトコルと権限を変えるT1〜T3はタスク点検、結合試験のみのT4は横断点検で確認する。

- [x] T1 · ペイン用の起動要求と受理結果を型で閉じる。
      対象: `crates/protocol/src/{pane_invocation.rs,web_preview.rs,web_preview/pane_open.rs}` / 調査 R2
      依存: なし
      AC: AC1, AC2
      現行のペイン封筒で起動の候補UUID・世代・任意の表示先を確認する。閉じた成功JSONと相関、他の権限・余分なキー・誤UUIDの拒否を単体検証し、独立点検する。
- [x] T2 · 共通依頼表にペイン接続の所有権と受理待ちをつなぐ。
      対象: `crates/server/src/runtime/panes/{hub.rs,preview.rs,preview/preparations.rs,preview/preparations/{offers_state,transfer}.rs}` / 調査 R2
      依存: T1
      AC: AC1, AC2, AC3
      現行runが同じ場合に候補と許可・ヘルパーを選ぶ。元接続と現在の依頼を照合する。期待UUID未登録・読取り未完了・別UUIDだけの読取りを拒否し、同一の依頼・期待UUIDの読取り後だけ受理する。管理WSと同じ16件枠を使う。仕事取得、起動情報、active、受理・転送の物理公開を元ゲートの閉鎖で止める。受理後に元接続を失っても別の証明で表示を維持する。受付前の失効、取消と受理の競合、受理直前の候補差替えを試験し、独立点検する。
- [x] T3 · ペインソケットの長い待ちと配布CLIの `preview open` を実装する。
      対象: `crates/server/src/runtime/{pane_invocation.rs,pane_invocation/preview.rs}`、`crates/sodactl/src/{main.rs,pane_invocation.rs,web_preview.rs}` / 調査 R1・R2
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4
      既存の候補・表示元の一覧から完全ID、先頭部分、省略を解決する。起動は一度だけ送る。独立した待ち枠、受付2秒・受理25秒・物理返信2秒/接続29秒・CLI30秒を検査する。起動要求がゼロバイトなら未送信とし、初回の書込み後の切断または成功返信の部分送出後の失効・EOFなら結果不明 `outcome_unknown` とする。各ケースで成功JSONと追送がないことを実ソケットで観測する。受理済みの結果だけの喪失も区別する。同じrunに限る物理try_writeと短い受付を独立点検する。
- [x] T4 · 配布Vue、実PTY、Chromium、OpenSSHで入口を受け入れる。
      対象: `web/src/components/PreviewViewer.vue`、`web/src/client.ts`、配布アセット、`web/tests/{client.test.ts,preview-gateway-browser.mjs}`、`scripts/smoke_web_preview_{gateway,registration}.py`、`scripts/smoke`、`docs/sodactl.md` / 調査 R1・R2
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC4
      A・Bのペイン内で配布CLIを実行し、実ブラウザーで同じ依頼を認可・読取り・受理し、CLIの成功結果と照合する。非選択中は受理を保留し、再表示すると同じ依頼で続行する。実ブラウザーの502・本文中断・別iframeだけの成功では元CLIに成功JSONが無いことを観測する。CLI切断、候補差替え、Bの物理切断を別々に試し、読取り待ちのiframeと上流の回収、別表示とAの端末の継続を照合する。受理後に元CLIの結果だけを失う場合は、同一依頼のアプリWSで再度エコーを観測する。CLIの使い方と起動検証を残し、横断点検に含める。
- [x] T5 · 同じブラウザーの表示先に届く別の依頼を受理する。
      対象: `web/src/components/PreviewViewer.vue`、配布資産、`web/tests/preview-gateway-browser.mjs`、`scripts/smoke_web_preview_gateway.py`、`docs/sodactl.md`、サーバーの試験用送出保留 / 調査 R1・R2
      依存: T4
      AC: AC2, AC3
      実ブラウザーで、先に受理したiframeとアプリWSを保持したまま同じ表示先の次の依頼を受理する。各依頼のDOMとCLI結果を照合し、受理済み表示の切替、一件だけの閉鎖、次の未受理依頼を取消した後も同じ先行表示が継続することを確認する。Bの一覧返信のキュー投入前に一件閉じ、拒否の後の同じOpenSSHチャネルと生き残ったアプリWSを照合する。表示と接続の所有を変えるため独立点検する。
- [x] T6 · 一件の閉鎖が共有ブラウザー／ヘルパー接続に波及する競合を直す。
      対象: `crates/server/src/runtime/{panes/preview/preparations*,preview_stream.rs,ws/preview.rs}` と実Unix・WS・SSHの試験 / 調査 R2
      依存: T2, T5
      AC: AC3
      受理済みの表示を明示的に閉じたとき、キュー投入前の古い転送返信は対象RPCの拒否を返す。同じ表示元、ヘルパーとrunの失効の扱いを維持する。ブラウザーの閉鎖と元ペインのEOFを競合させ、元接続の確定失効を対象依頼の未検出として返す。旧データを送らず、共有WSと別表示のTCPまたはWSで往復する。各失敗の負対照と独立点検を行う。
