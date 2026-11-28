# レビューガイド: 端末へのローカル・SSHファイル転送

通常認証の配布Vueで、ドロップとキーボード操作できるファイル選択から、現在の端末へ一つの引用済みパス列を渡す。ローカルHTTPとSSH先Bの保存を同じ所有・上限で扱う。ファイルリンク・OSアプリ起動や旧Node設定の引継ぎは含まない。

```mermaid
flowchart TD
  UI[ドロップ / ファイル選択] --> Q[同じrunの有界入力列]
  Q --> L[ローカルHTTP]
  Q --> R[SSHの型付きWS stage]
  L --> B[共有Broker / 単一保存枠]
  R --> B
  B --> W[独立Part / worker / 認可付きrename]
  W --> P[認可付き応答 / 既知パス列]
  P --> Q
  Q --> T[現在runへ一回貼付 / Enterなし]
  W --> S[実settlement後に保存枠を返却]
```

## 確認したい境界

- `crates/server/src/runtime/dropped_files/ingress.rs:204` / `:375` / `:495`: Partは64KiB独立コピー、queue2。呼出側へUnknownを返しても、監督は実worker収束までpermitを保持する。閉じたsendではownerの期限・失効理由を保存する。
- `crates/server/src/runtime/ws/dropped_file.rs:73`: begin前からの取消、処理中とACK待ちを含む4chunk窓。Bの保存結果をAの保存へ置き換えず、成功公開は物理書込まで認可する。
- `web/src/client.ts:1400` / `:1443` / `:1482`: 同じ物理対象の単一input jobに固定。取消・20秒は既知prefixも無貼付、期限内の後続失敗は既知prefixだけ。commit結果不明を再送しない。終了済み専用IDは有界に退役する。
- `web/src/components/TerminalPane.vue:33` / `:53` と `web/src/terminal.ts:83`: 追加dropでも元の取消を残す。OS chooserのowned復帰と1004再設定を狭く扱い、通常のfocus報告を保つ。

## 実証と限界

各タスクのローカルコミット、関連unit、配布Chromium・実OpenSSH/B/PTY、実OS chooserと負対照、固定commit `6eacae9a` の作業外smoke、crossとfresh finalを通した。詳しい条件と失敗の生出力は[test-result.md](test-result.md)。SSH256MiBは単回15.895秒で完了したが回線・負荷依存、明示遅延では20秒で無貼付/保留キー解放。正式なOS別の常駐・ピーク資源比較は親の性能受入に残す。
