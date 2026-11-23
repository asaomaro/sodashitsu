# タスク · Web端末のローカルファイルドロップ

- [ ] T1: ファイル捕捉、メタデータ、保存パス検証とPOSIX入力、HTTP失敗表現を実装する。独立点検対象。
      対象: `web/src/dropped-file.ts` / [A1](research.md#a1--固定-typescript-実装) [A2](research.md#a2--rustサーバーとvueの既存部品)
      依存: なし
      AC: AC1, AC2, AC3
- [ ] T2: 物理接続、実行、画面スコープと有界FIFOにファイル送信を結線する。順序、失効、期限、リトライの無効化を検証する。独立点検対象。
      対象: `web/src/client.ts` と `web/tests/client.test.ts`（先行キー、後続キー、先に登録した保留枠、同じ入力先の期限、切替後の遅延応答） / [A2](research.md#a2--rustサーバーとvueの既存部品)
      依存: T1
      AC: AC2, AC3, AC4
- [ ] T3: 操舵室と固定エージェント端末に実イベントと表示を結線し、真正の配布サーバー、Chromium、PTYで確認する。独立点検対象。
      対象: `web/src/components/{TerminalPane,PaneView,WorkspaceSession,AgentTerminalWindow}.vue`、`web/src/main.ts`、`web/tests/terminal-dropped-file.spec.ts`（未選択ペインの遅延と順序、固定ウィンドウ、端末外、空、実ファイルとPTY）、Web配布物 / [A1](research.md#a1--固定-typescript-実装) [A2](research.md#a2--rustサーバーとvueの既存部品)
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4
