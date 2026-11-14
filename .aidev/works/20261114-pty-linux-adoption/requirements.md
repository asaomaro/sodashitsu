# 要件: Linux PTYの独立採用試験

## 背景 / 課題
利用者の全移行taskをaidev/autonomousで完了する指示を継続し、親20261114-rust-migration T3のPTY adapterを進める。terminal libraryはfinite解析/応答役割までで、実PTYは未実装（docs/terminal-core.md、親tasks T3）。既存NodePtyBackendのspawn/read/write/resize/pause/kill境界をrootが読み、隔離したRustのOS採用試験が必要。charterなし。

## 目的 / ゴール
Linux上で独立した端末プロセスを起動して端末として読み書き・リサイズ・終了でき、待ちや停止で資源が際限なく増えず、実利用paneへ影響を与えず後続server結線の根拠が得られる状態。

## ユーザーストーリー
- US1: 利用者として、Rust基盤でもシェルやTUIが実端末として動いてほしい。パイプへの置換で端末機能を失いたくないから。（AC1, AC2）
- US2: 利用者として、出力が多い/入力を読まない/終了しないプロセスでも制御が戻り、停止で所有した資源が片付いてほしい。常駐基盤の安定性と軽量性を保ちたいから。（AC2, AC3）
- US3: 保守者として、Linuxで実証した能力と未実装OS/更新能力を区別したい。未検証の互換や二重所有を製品へ持ち込まないため。（AC4, AC5）

## スコープ
### 対象
Linuxの独立PTY adapterと採用試験。明示program/args/cwd/env/寸法で起動、raw bytesのread/write、端末寸法とpixel寸法resize、終了観測/停止/回収、逆圧/有界性の検証。再利用可能なOS境界を作り、実端末子で検証する。
### 対象外
稼働server/paneの操作、PTY adoption/handoff/broker、Windows ConPTY/macOS実機、server/TUI/terminal stateの製品結線、UTF8分割decoder/ANSI serializer/live session。対応していない能力を明示し、全体T3を完了扱いしない。

## 機能要件
- F1: 子はcontrolling terminalを持ち、stdin/stdout/stderrの端末性・指定argv/cwd/env/初期寸法を実際に観測できる。環境/引数に勝手な補完やshell解釈をしない。
- F2: raw bytesはUTF8へ損失変換せず扱う。read停止/再開やwriteの滞留は有界で、永続的な無制限queueを作らない。callerへのpartial/WouldBlock/終了と処理期限の契約を設計で確定する。
- F3: resizeの列/行/画素はOSで観測でき、不正指定で既存端末を変えない。signal通知も実子で確認する。
- F4: 終了コード/合図/EOFと残出力の扱いを明示し、所有した子/通常の子孫group/FDを停止・回収する。PID再利用を誤ってsignalしない。ownership失効と逃げた子孫の境界を明示する。
- F5: 未対応OS/更新能力を成功扱いせず、Node由来仕様とRust実証・未検証を分けて記録する。

## 非機能要件 / 制約
既存Vue/Node拡張/Pythonと製品wire方針を維持。元repo/稼働プロセス/実state/paneを変更しない。明示的に起こしたfixtureだけを停止する。新規実体IDはUUIDが必要な場合だけ導入し、OS PIDを製品entity IDと混同しない。依存版/license/MSRV/unsafe境界を調査し、他のlibrary APIや全体lockの不必要な更新を避ける。task単位local commit、途中push無し。

## 完了条件 (受け入れ基準)
- [x] AC1: 隔離した実PTY子がstdin/out/errのTTY・controlling terminal、指定argv/cwd/env/geometryを観測し、rawの非UTF8を含む往復を損なわない。
- [x] AC2: 出力飽和/read停止再開/入力を読まない子の試験で有界性と制御復帰を実証し、partial/WouldBlock/期限/EOFと残出力の契約を文書化する。
- [x] AC3: 実resize（列/行/画素・SIGWINCH）、不正寸法の不変、通常終了/異常終了/停止/子孫group/FD回収/PID所有の検証を行い、未検証の逃避ケースを明示する。
- [x] AC4: Linuxでの採用結果と未対応OS/更新/製品結線を明示し、rootで原典と採用依存の一次照合・版/license/lock/unsafeを監査する。既存terminalのfinite利用制約を緩めない。
- [x] AC5: 重要taskcheck/cross/適切なtests/外部committed smoke/独立最終reviewと修正再review、local task commitを通し、親T3未完了で次taskへ継続する。

## 未確定事項 / 調査
portable-pty候補と既存nix/rustix/owned kernel ttyの可用性、非blocking I/O/取消/逆圧、child/groupの待機とPID所有、drop/失敗経路/FD閉鎖、原典の実境界をresearchで確認する。調査結果で契約と実装方式を決め、機能やOSの成立を推測しない。
