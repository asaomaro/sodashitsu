# 調査 · ペイン質問の条件とプレビュー

参照したTypeScript版は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。Rust版はT8.20の受入後を起点とする。

## 条件表示と回答

- 旧CLIは `packages/protocol/src/ask.ts` の `normalizeAskSpec` で条件の候補を文字列配列に揃え、未知の質問IDを拒否し、既知の後続IDを受理する（行664付近と `ask.test.ts` の条件試験）。`collectAsk` と `checkAskAnswer` は定義順に採用済みの回答を参照する。`third_party/ask-form/ask-form.js:704` の `visible` と `collect` も同じ順で、隠れた入力の値はコントロールに残るが送信データに入らない。
- `docs/sodactl.md` の型一覧には `single` と `multi` が条件とある。実際の `askVisible` は文字列・文字列配列を比較し、`checkAskAnswer` は採用済みの `text`・`edit`・`rank` も比較対象にできる。`table` の辞書は比較しない。条件の評価順は実装とfixtureを採る。入力の型を無理に文字列化する旧正規化は現行Rustの厳密な入力規則に合わせない。
- 現行Rustの `crates/protocol/src/pane_question.rs` は `Form::new`、`Form::answers/check_answers/answer_outcome` が同じQuestion列を使う。`web/src/pane-questions.ts` の `initialQuestionAnswers` と `questionResponse`、`web/src/components/PaneQuestions.vue` の `draft` と確定がブラウザー側の実装位置。現在の48KiB回答と必須判定、`edited`、不正キー拒否を保持する。

## メディアの境界と所有

- 旧 `packages/server/src/ask/AskMedia.ts:111,309,331,344,372` は参照を正規化して重複除去し、準備中にも量を予約し、配る定義には質問内のメディア参照だけを置く。`mediaSniff.ts` は拡張子と本文を照合する。`packages/protocol/src/ask.ts:10,39–64` に定義256KiB、媒体8MiB、Markdown・テキスト2MiB、24MiB/質問・32件、128MiB全体の枠がある。旧版の別枠にはローカル限定100/200/400MiBもあるが、現在の要件は接続の場所で緩和しない共通枠を採る。
- 旧 `RemoteImageFetcher.ts:119,139,231,309` はDNSの全応答を公開IPか検査し、検査したIPへ接続する。リダイレクト先で検査をやり直し、Cookieなどは送らない。増分を `AskMedia` に通知し、残り容量を超えた受信を中断する。関連試験は `RemoteImageFetcher.test.ts` と `AskMedia.reserve.test.ts`。本物の取得実装では検査済みソケット接続と証明書の元ホスト照合の両方が必要。
- Rustの `crates/artifacts/src/file.rs:104` は非ブロッキングにopenしてfdでファイル種別を調べ、`crates/artifacts/src/io.rs:111` は有界ジョブ・取消・回収を持つ。表示成果物にはルート内の相対パス制約があるため、質問が同じOSユーザーの通常ファイルを読む場合はそのルート検証の目的を区別する。現行サーバーで固定済みの `reqwest 0.13.5` はテスト依存。ローカルの同版ソース `async_impl/client.rs:1436,2316` と `response.rs:310` にプロキシ無効化、承認済みアドレスの固定、増分読取りがある。
- アンカーは `crates/sodactl/src/pane_question.rs:46–134`、`crates/server/src/runtime/pane_invocation/question.rs::serve` と `runtime/questions.rs::{reserve_socket,open}`。現在は認証後に二段目を有界に読み、待機中にCLI接続・元run・画面の変更を追う。準備はこの所有の下で開始し、公開前の容量も同じ寿命で返す構造が必要。生ファイルの参照と公開用メディアIDを区別する。

## 配信と隔離画面

- 旧 `AskService.ts:326` の取得は質問・ID・offsetを照合し、`packages/web/src/ask/mediaUrl.ts:44,74` が分割取得して表示用に変換する。旧 `packages/protocol/src/image.ts:13` の768KiBはbase64だけで1MiBに達する。現行の `crates/server/src/runtime/ws.rs:28` の1MiBフレームに入れる場合はJSONの包み分を含めて小さくする。`runtime/ws/questions.rs::handle` と `runtime/questions.rs::Screen::with_current` が、質問・元run・実画面を最終同期受付まで保持する。現在のA/Bの中継は、その接続のWSでBから届いた内容を同じブラウザーへ返す。
- 旧 `packages/web/src/components/AskViewer.vue:54–97` は受信元Windowが現在開いている枠か検査し、本文だけを渡す。枠からの「確定キー」の通知は親側の操作を確定させない。隔離CSP、リンク修正、リソースの許可は `packages/server/src/http/HttpServer.ts:48,168` と `packages/web/public/ask-view/{html,markdown,keys,links}.js`。Mermaidは `markdown.js:64` で必要時だけ読み、同梱資産は5,493,176バイト。ブラウザーE2Eは `packages/e2e/src/specs/{ask-media,ask-view}.spec.ts`。
- Rustの `crates/server/src/runtime/assets.rs` は固定パスだけを配り、表示用フレームのCSPを通常ページと分ける。通常ページの画像は同一オリジンだけで、音声は既定で許可されていない。`web/src/display-frame/{host,sanitize}.ts` に不透明originのフレームと静的サニタイズの実装がある。質問用の動的メディアをこの権限に漏らさず配り、遠隔のパス・URLはブラウザーへ開示しない形を選ぶ。
- 既存Vueはダイアログの見出しへ初期フォーカスを置き、終了時に前の位置へ戻す。APGは大きなモーダルで見出しへの初期フォーカス、Tabの循環、Escでの離脱を扱う。遅延がある成果物のタブは、左右・Home・Endでフォーカスを動かし、Enter/Spaceで開く方式が候補になる。 [W3C Modal Dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) [W3C Tabs](https://www.w3.org/WAI/ARIA/apg/patterns/tabs/)
