# 要件: 新規利用向けSodashitsu Rust版

## 背景 / 課題
エージェント実行基盤の常駐負荷を下げるためRust版を作る。利用者は2026-11-15、完全新規利用でよく、Node版の初回引継ぎと互換処理を全廃し、設定変換は必要時の独立プログラムに限定するよう指示した。旧rust-migration/server-auth-serviceの互換受入は終了した。全製品の機能開発は継承する。charterなし。

## 目的 / ゴール
利用者が新規stateからRust製Sodashitsuを導入し、エージェント・端末・拡張・会話・通知・設定・音声等を使える状態にする。本体はRust版の現行仕様だけを実装し、不要な互換処理を抱えない。

## ユーザーストーリー
- US1: 利用者として軽量なRust版を新規に使いたい。旧環境の引継ぎ処理を常駐本体に含めたくないから。（AC1, AC2, AC14）
- US2: 利用者としてサーバ/CLI/TUI/Vue/デスクトップから一貫して操作したい。エージェントを継続運転し必要な表示・入力を行いたいから。（AC3, AC4, AC5, AC10, AC11）
- US3: 拡張開発者としてNodeで動くJS拡張とRust拡張を導入したい。通常の拡張機能を使いたいから。（AC6, AC7, AC9）
- US4: 利用者として資格情報・承認・プロセス・保存を安全に扱いたい。失効/取消/障害で権限を復活させたくないから。（AC8, AC15, AC16）

## スコープ
### 対象
互換専用処理の除去、Rust nativeのdomain/保存/認証/protocol/拡張manifest、サーバ/CLI/TUI/desktop、Vue接続、Python音声、OS/性能/配布・導入。既存の安全なprocess/IO/persist/認証actor/軽量Cellは通常機能に必要な部分を再利用する。
### 対象外
Node版のprocess/PTY/state/session/資格情報/承認を引き継ぐ処理、旧形式受理・救済/default/alias、JSのUTF16/locale/JSON.stringify/xterm特有quirksの再現、旧版とのbyte一致を要求する比較基盤。設定コンバーターは必要になった場合だけ別work/別実行プログラムとする。稼働環境は変更しない。

## 機能要件
- F1: 現行Rust形式を一つ定義して直接読む。不明な形式や不正値は明示的に拒否する。旧版を推測して受理/変換しない。
- F2: workspace/tab/pane/agent等の新規entityはUUID。Rust版が保存したID/設定は通常の再起動で維持する。
- F3: サーバの状態所有を単一化し、PTY入出力・再接続・画像・IME・clipboard・フォーム・workspace操作・予約・利用状況・連携を扱う。元資料は機能一覧として用い、移植互換を要求しない。
- F4: JS拡張はNode、Rust拡張はnative argvで起動し、現行NDJSON/manifestで承認・導入・有効化・停止・ログを提供する。
- F5: frontend/desktopは現行Rust APIを使う。複雑な端末窓はVue/WebView、立ち絵/会話/通知/設定はnative UI、音声合成Pythonを使う。
- F6: 入力・メモリ・queue・実行並列数を有界にし、取消/停止/失効の所有を最後まで保持する。

## 非機能要件 / 制約
full/autonomous aidev、task別local commit後に作業ブランチをGitHubへpush。workの検証・独立最終review・strict検査後にPRなしでmainへ自律mergeし、mainもpush。履歴を維持し、squash/rebase/force pushなし（2026-11-29の利用者指示）。参照repo/実state/実資格情報/稼働processは不変更。最後の独立reviewと修正再reviewは必須。新旧同条件の性能比較は許容するが、旧挙動の再現を実装条件にしない。記録・過去commitは履歴として保持し、廃止処理は現treeから削除する。

## 完了条件 (受け入れ基準)
- [ ] AC1: サーバ/CLI/TUI/desktop処理がRust配布物で動き、Node/Python/WebViewの通常役割を明記する。
- [ ] AC2: 本体に初回移行/旧形式受理/互換分岐がなく、native形式で保存/復元・UUID/設定保全を検証する。
- [ ] AC3: VueとRustの現行HTTP/WS/binary/認証/イベント/入力所有の結合・E2Eが通る。
- [ ] AC4: soda/sodactl/TUIの現行操作・JSON・終了コード・利用者手順を検証する。
- [ ] AC5: live端末状態、snapshot/再接続、Unicode、代替画面、画像、応答、resizeをnative仕様で検証する。旧xterm profile/quirk再現を持たない。
- [ ] AC6: NodeとRustの拡張を現行仕様で起動/通信/停止し、Node resolverをRust executableと分離する。旧登録adapterを持たない。
- [ ] AC7: 単一の現行manifestでJS/nativeを配布・導入し、path/権限/整合性/サイズ/OS targetを検証する。
- [ ] AC8: 認証・失効・Origin/Host・承認・scope・入力権限の拒否経路を検証し、古い資格情報の受理処理を持たない。
- [ ] AC9: NDJSONのUTF8/行長/流量/queue/逆圧/ログ/EOF/停止/再起動/子孫回収を現行契約で検証する。
- [ ] AC10: native立ち絵/会話/通知/設定と録音/画面取得/OS読み上げ/素材取り込みの操作・取消・終了を検証する。
- [ ] AC11: Vueの端末・pane機能を現行APIへ接続し、必要時WebView/IME/画像/clipboard/フォーム・権限分離・終了を検証する。
- [ ] AC12: Python音声合成・再生・停止とnative録音/OS音声の役割を検証する。
- [ ] AC13: Windows/WSL/Linux/macOSの対応水準と実機結果を明記し、未検証を受入済みとしない。
- [ ] AC14: 性能目標は旧design「性能予算」（20261114-rust-migration/design.md:264–295）と固定条件fixtures/perf/conditions.jsonから継承する。比較基準BはNode版HEAD176b20258b2082fa92b70abebc07e08e3023caefを別state/portで新規起動した同機能・同入力の正式測定値とし、artifact hash/OS/runtime/プロセス群を固定する。1/9/32pane・132x43・history5000、idle warmup60s/採取180s×3trial、CPUは1論理core=100%、Linux PSSはMiBの対象群合計の中央値、latencyは操作別30回のp95(ms)。server+TUI PSS<=0.70B、idle CPU<=max(0.8B,0.5%)、load CPU<=B、全体PSS（通常Node拡張/Python/UI含む）<=1.05B、操作遅延<=max(1.10B,B+5ms)を満たす。条件/単位/各trialはdocs/migration/performance.mdとconditions.jsonに従う。打鍵と端末出力の正式WSL2比較は結果を台帳に記録した。負荷CPU改善と他の測定が完了するまで、この基準は未受入。予備値/未測定の明記を合格の代替にせず、正式結果が全基準を満たすことを完了条件とする。
- [ ] AC15: Rust版自身の正常停止/再起動/更新/障害復旧・process所有を隔離環境で検証する。Node版からの切替は要求しない。
- [ ] AC16: 大規模変更を独立workへ分割し、各taskのlocal commit/検証/smoke/独立review・修正再reviewを記録する。
- [ ] AC17: 新規導入・現行設定/API・依存・OS制限を文書化し、本体にコンバーター/移行導線を含めない。

## 未確定事項 / 調査
削除対象と再利用する通常機能の境界、native domain/auth/extension/protocol/terminalの簡潔な仕様、アプリを利用可能にする実装順をresearch/designで確定する。現在の監査で旧SessionFile validator、JS JSON/UTF16/locale処理、旧command adapter、xterm profileを検出した。
