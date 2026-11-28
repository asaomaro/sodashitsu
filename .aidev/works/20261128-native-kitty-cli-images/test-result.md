# 検証記録

## T2 局所検証

`web/src/components/AgentTerminalWindow.vue` の既存 `Client` に画像オプトインを追加した。固定run・所属・失効を保つ契約と実窓スモークの購読paramsを更新した。新しい graphics 単体ケースはクライアントの受け渡しと同run入力を確認するもので、実画素の受け入れはT3で行う。

- `cd web && pnpm exec vitest run tests/client.test.ts tests/protocol.test.ts tests/terminal.test.ts`: 230 passed、exit 0。
- `cd web && pnpm run typecheck`: exit 0。
- `cd web && pnpm exec playwright test --config playwright.inline-paint.config.ts`: 既存描画所有/Blob解放/履歴の4 passed、exit 0。
- `scripts/smoke_desktop_agent_webview.py` のPython AST構文検査: exit 0。実WebKit窓はT3の同一候補から検証する。

初回Playwrightは通常configから画像専用specを指定したため `No tests found`、exit 1。専用configへ訂正した結果は上記のとおり。実装失敗や成功件数に混ぜない。アンカー外のconfig探索は1件。新機能追加であり既存不具合の是正ではないため、旧版Rust全体の負対照buildは実施していない。

コマンド・PTY/session/終了情報を含む生ツール記録: `.git/aidev-notification-fixtures/kitty-ui-t2/tool-results.json`。局所結果を全workの受け入れ完了として扱わない。
