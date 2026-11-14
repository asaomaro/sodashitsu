# Rust 移行方針の対抗レビュー

対象は `/tmp/soda-resource-audit/migration-policy-review.txt` の最新方針。既存 JavaScript 拡張は Node.js 据え置き、Rust 製拡張を追加する。Bun/QuickJS/Boa の導入は対象外として評価した。2026-11-14。製品コード・設定・稼働プロセスは変更していない。

**判定：構成方針は条件付きで採用可能。致命的な構成矛盾は見つからない。ただし、「全面を一括で書き換えれば軽量化する」という実装計画の承認には反対する。**

別プロセス＋NDJSONを維持して Node/Rust 拡張を共存させること、Vue の端末機能を再利用すること、音声 Python を維持することには合理的な境界がある。以下の指摘の多くは現在のコードに発見した新規不具合ではなく、方針を実装仕様へ進める際の必須条件である。方針段階で特に不足するのは、測定に結び付いた受入基準と、既存稼働を壊さない段階移行・切戻しの扱い。

## 1. P1：軽量化の受入基準がなく、最大の観測 CPU 負荷は今回据え置く拡張に残る

- **事実**：保存済み `summary.json` の本体・TUI・拡張の **6 プロセスだけ**を集計すると CPU 平均は約25.61%（1コア100%）。うち4拡張が約16.21%、約63%を占める。本体＋TUI の PSS は約257MiB、4拡張は約254MiB。これらは Windows UI、音声、実行中エージェントを含む全体比ではない。
- **事実**：計測は2分、CPUスタック/ヒープの内訳は未取得、完全アイドル・長期増加・ソース/dist同一性も未検証。終盤に読み取りベンチが重なっている。
- **推論**：Node拡張据え置きは移行費用の抑制として妥当だが、本体をRustにしても観測上の主要CPU負荷は直接は消えない。言語置換を軽量化効果の代わりに扱うと、費用に対して改善が小さくなる。
- **必須条件**：本体・端末UI・拡張・Windows表示・音声を分け、同じ pane 数/出力量/表示状態で CPU、常駐メモリ、応答遅延の予算と測定法を先に決める。単体WS/RSS合計だけでOS物理RAMの削減量を約束しない。拡張の全件再確認削減は別PJへ連携済みの残存改善として扱う。
- **根拠**：[summary.json](evidence/20261114/summary.json)、[bench-results.json](evidence/20261114/bench-results.json)。

## 2. P1：エージェント窓を Vue のままにしても、サーバ/TUI の端末エミュレーター置換は残る

- **事実**：サーバの `Mirror` は xterm/headless と serialize を使い、再接続用画面、スクロールバック、入力モード、CWD、タイトル、進捗、DA/色/画素の問い合わせ応答まで担う。TUI も独自に xterm/headless と Unicode11 を持ち、問い合わせ応答はサーバだけが返す設計。
- **推論**：RustのPTYライブラリだけでは機能を置換できない。端末コアの違いで折り返し・全角幅・代替画面・再接続snapshotが変わると、Vue側の表示だけでなくエージェント判定/入力/会話抽出も退行し得る。ここが未成立なら「サーバもTUIもNode不要」の完了条件を満たせない。
- **必須条件**：サーバ側の端末状態・再serializeとTUI描画を独立した技術検証項目にする。実際のClaude/Codex等の出力記録、全角/絵文字、代替画面、画像、質問応答、リサイズを使って旧実装と比較する。既存TUIの機能表を移行の受入表にする。
- **根拠**：[Mirror.ts:17](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/terminal/Mirror.ts:17)、[Mirror.ts:104](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/terminal/Mirror.ts:104)、[PaneTerminal.ts:51](/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/term/PaneTerminal.ts:51)、[tui-parity.md:37](/workspaces/sodashitsu-main-live-assistant-agents/docs/tui-parity.md:37)。

## 3. P1：PTY・保存状態・live handoff の移行/切戻し方式が必要

- **事実**：現live handoffはUnixのexecveを跨ぐPTY master fd継承と、nonce/pid/期限つきmanifestの検証を使う。Windows側には worker/supervisor を介す別経路がある。session保存もschema 1とZod検証・atomic fileを使う。
- **推論**：Rust版を別プロセスとして新規起動するだけでは既存paneを引き継げず、更新でエージェントを失う恐れがある。新旧サーバが同じstate-dirを同時使用したり、新版が保存形式を更新すると切戻しも壊れる。構成としては解決可能だが、方針には更新時の可用性が書かれていない。
- **必須条件**：初回移行を停止更新にするか、Node→Rust間でも無停止引継ぎを要求するかを仕様化する。旧版へ戻せる保存形式/バックアップ・単一所有ロック、更新失敗時のPTY/拡張/エージェントの扱いを決める。別state-dirの比較環境で試し、稼働状態へ直接上書きしない。
- **根拠**：[HandoffManifest.ts:8](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/handoff/HandoffManifest.ts:8)、[handoff/preflight.ts:9](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/handoff/preflight.ts:9)、[main.ts:40](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/main.ts:40)、[SessionFile.ts:102](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/persist/SessionFile.ts:102)、[atomicFile.ts:6](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/persist/atomicFile.ts:6)。

## 4. P1：「同じWebSocket/REST」だけでなく、既存の振る舞いを互換対象にする必要がある

- **事実**：端末は独自binary frameを使い、SNAPSHOTにはLEのcols/rowsとserialize済みANSIが入る。WS upgradeはOrigin/Host、ready状態、認証、machine routingの順に検査する。localSettings権限はloopback・proxy header等を検査している。
- **推論**：ルート名/JSON構造だけの一致では、復元中のhello、イベント順、再接続、入力所有権、遅いクライアント時の流量制御や権限が変わる。Zod→Rust変換の既定値・省略/null・未知項目・数値/文字列境界の扱いも互換対象。
- **必須条件**：Vue/client-coreを継続するなら、新旧サーバに同じ入力を与える契約テストを移行の基準にする。binary golden、成功/拒否の両方、ログアウト/再接続/復元/複数マシン/画像転送の現行E2EをRust版にも適用する。native UI向けに安易な別認証入口を足さない。
- **根拠**：[frames.ts:1](/workspaces/sodashitsu-main-live-assistant-agents/packages/protocol/src/frames.ts:1)、[WsServerWs.ts:124](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/ws/WsServerWs.ts:124)、[WsServerWs.ts:168](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/ws/WsServerWs.ts:168)。

## 5. P1：Rust製拡張は、実行方式よりも配布・Node解決・承認互換の変更が大きい

- **事実**：パッケージは`.mjs`限定、1ファイル8MiB/全体32MiB。展開ファイルは0600。登録コマンドはprojectで`node`、userで`process.execPath`＋JS entryを使う。
- **具体的な落とし穴**：このコードをRust CLIへ機械的に移すと、user拡張のJSをRust CLI自身に渡すことになる。nativeバイナリも0600のままではUnixで直接起動できない。
- **必須条件**：既存JS entryを維持するmanifest互換と、native entryのOS/CPU/ABI（Linux glibc/musl等を含む）選択、実行権限、依存ライブラリ、上限の扱いを設計する。Node実行ファイルの解決をCLI自身の実行パスから分離する。既存登録を黙って別コマンドに書き換えず、承認digest・導入時無効・整合性検査を維持する。native追加は既存Nodeサーバでも先に実装できる独立した小さな移行段階。
- **根拠**：[pluginPackage.ts:48](/workspaces/sodashitsu-main-live-assistant-agents/packages/client-core/src/node/pluginPackage.ts:48)、[pluginPackage.ts:71](/workspaces/sodashitsu-main-live-assistant-agents/packages/client-core/src/node/pluginPackage.ts:71)、[pluginPackage.ts:343](/workspaces/sodashitsu-main-live-assistant-agents/packages/client-core/src/node/pluginPackage.ts:343)、[pluginPackage.ts:357](/workspaces/sodashitsu-main-live-assistant-agents/packages/client-core/src/node/pluginPackage.ts:357)、[docs/extensions.md:64](/workspaces/sodashitsu-main-live-assistant-agents/docs/extensions.md:64)。

## 6. P1：NDJSONの採用自体に反対しないが、「JSONを1行ずつ読む」だけに縮小してはいけない

- **事実**：現実装は4MiB/行、UTF-8不正拒否、要求/バイトrate制限、bounded queue、通知coalesce/drop、write stall、再起動backoff、ログ制限を持つ。子プロセスはPOSIX process group / Windows taskkill treeで停止する。
- **推論**：unboundedなRust channel/lines読込へ置換すると、遅い拡張・改行しない大量出力・細切れstdout/stderrでサーバのメモリが増える。Rust子のstdout bufferingでhello/結果が届かずdeadlockする可能性もある。再起動後の古い要求や重複実行もrunIdと結果対応で管理する必要がある。
- **必須条件**：既存定数と過負荷/不正入力/停止のテストを移植する。Rust拡張SDKには行単位の書込の直列化、flush、stderrログ、切断/終了処理を提供する。大きな動画・音声はNDJSONへ無制限base64化せず、既存artifact配信等を維持する。別プロセスであってもsandboxではない現境界は明示したままにする。
- **根拠**：[ExtensionProcess.ts:31](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/extensions/ExtensionProcess.ts:31)、[ExtensionProcess.ts:169](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/extensions/ExtensionProcess.ts:169)、[lineReader.ts:3](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/extensions/lineReader.ts:3)、[extension.ts:27](/workspaces/sodashitsu-main-live-assistant-agents/packages/protocol/src/extension.ts:27)、[extensionLaunch.ts:23](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/extensions/extensionLaunch.ts:23)。

## 7. P1：デスクトップnative化はレイアウト移植ではなく、メディア機能・認証境界とWebView寿命の再設計

- **事実**：現在のローカル画面はgetUserMedia/MediaRecorder、getDisplayMedia、speechSynthesis等を使う。Python音声基盤とは別に、録音・画面取得・OS音声のブラウザ依存がある。remote操舵室はnative preloadなしのWebContentsViewへ分離し、別partition、navigation制限、cookie・permission制御を使う。
- **推論**：「立ち絵/会話/通知/設定だけnative」と定義しても、ツール画面と会話に付随する録音/添付/認識/読み上げの境界が曖昧なままでは機能が落ちる。WebViewを隠すだけならプロセスとメモリが残り、全終了すればcookie/接続/下書き/再認証に影響する。native shellがremote Vueへ強いOS権限を直接公開すると現分離が壊れる。
- **必須条件**：nativeへ移す機能、残すWebView、OS APIで代替する機能を表で固定する。会話/ツールのIME・アクセシビリティ・録音取消等と、透過/非フォーカス/クリック透過/トレイ/DPI/複数画面をWindows実機で先行検証し、Linux/macOSも対象とする。必要時WebViewは別プロセスとして終了を観測できる構成を候補にし、再接続とcookie保存/切断失効/permission分離の仕様を作る。UIを閉じてもPTYが残ること、録音等は意図した条件で止まることを両方検証する。
- **根拠**：[recording.js:88](/workspaces/sodashitsu-main-live-assistant-agents/packages/desktop-assistant/assets/recording.js:88)、[capture.js:26](/workspaces/sodashitsu-main-live-assistant-agents/packages/desktop-assistant/assets/capture.js:26)、[tools.js:138](/workspaces/sodashitsu-main-live-assistant-agents/packages/desktop-assistant/assets/tools.js:138)、[main.ts:905](/workspaces/sodashitsu-main-live-assistant-agents/packages/desktop-assistant/src/main.ts:905)、[main.ts:1931](/workspaces/sodashitsu-main-live-assistant-agents/packages/desktop-assistant/src/main.ts:1931)、[desktop-assistant.md:160](/workspaces/sodashitsu-main-live-assistant-agents/docs/desktop-assistant.md:160)。

## 採用条件と推奨する進め方

1. **現行baseline・API/保存形式・機能の受入表を固定する。** 性能予算はユーザーの実利用シナリオに対して定義し、改善しない部分/据置部分を分ける。
2. **native拡張の配布/起動を独立して追加する。** 現行Node実装で既存拡張と互換・承認・停止・不正入力を検証する。
3. **native UI/WebViewの小さな縦断試作を行う。** 立ち絵＋会話＋端末WebViewの起動/全終了/再接続を実機で測り、表示差替の効果と機能を確認。旧Electronへ戻せる状態を保つ。
4. **Rust端末コアとPTY/handoffの技術検証を先に通す。** ここが成立する前にサーバ全サービスを大量に翻訳しない。
5. **バックエンド、CLI、TUIを互換テストで段階的に置換する。** 別state-dirで新旧を比較し、移行/切戻しを試験してから稼働環境へ適用する。比較のための二重起動は一時的に資源を増やすことを測定から区別する。

方針採用への結論は「上記条件を移行計画へ追加して進める」。Node拡張を維持する判断の撤回や、NDJSONを別方式へ置換する必要は見つからない。最優先の反証試験は、(a)端末状態互換、(b)UI非表示時にWebView関連プロセスが本当に終了するか、(c)ユーザーシナリオでの改善量、(d)失敗時のpane/状態保全、の4つ。

このレビューはローカルソースと保存済み実測の点検であり、移植後の性能、Rustライブラリ選定、OS実機互換、実行中distと参照ソースの完全一致を保証するものではない。
