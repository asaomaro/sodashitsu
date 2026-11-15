# タスク: Rust 移行全体の段階受入

## 実装方針

独立して検証・配布できる部分は別 work にする（subtask ではない）。
この tasks は全体進捗の受入台帳であり、巨大な単一 coding/PR を指示しない。
各項目は担当 work の build/test/smoke/独立 review/deliver と必要な統合検証が終わったときだけチェックする。
全体 AC は全段階の実証までチェックしない。文書作成/試作/部分実装を製品完成に読み替えない。

## 作業順序と依存関係

下の `依存:` に従う。各 work の先行入力が独立して固定済みなら、その部分の別 work は先行できる。
例: W1a binary は research の source hash と8ケースを起点にでき、全 API 台帳の完成を待つ必要はない。
この先行は依存した契約部分だけに限り、全体タスクの完了や依存達成は記録しない。
単独の work に本全体 work の deliver 依存を置くと循環するため、採用済み design/fixture の hash を入力にする。

## リスク / 留意点

- Node→Rust 初回切替は計画停止を採用（利用者承認、D9）。T12 は最終保存・停止後コピー・復元/切戻しを検証し、実際の停止日時/対象は適用段階で扱う。
- 最終 OS 成立を推測しない。実機がなければ未検証として残す。
- 別 work へ移っても current と CLI 状態を保つ。全体 work の coding 完了を先に承認しない。
- Rust ツールチェーンと Node 開発用依存を製品常駐依存と区別する。

## テスト方針

各 work は専用の受入基準と実 smoke を持ち、重要タスクに taskcheck、最後に cross と独立 review を行う。
T1〜T12 の受入根拠を docs/migration の台帳へ戻す。形式検査だけで全体完了としない。
予算は design「性能予算 / 比較方法」、元資料は research 実装アンカーを参照する。

## タスク

- [x] T1: 契約/機能台帳、oracle/corpus、同条件性能 baseline を固定する（W0）。
      対象: `tools/compat`, `tools/perf`, `docs/migration`（新規） / design E1〜E13、research A1〜A20
      依存: なし
      AC: AC3, AC4, AC5, AC13, AC14, AC16
      点検: protocol/安全に関わる実装は担当 work の taskcheck。文書は最後の cross/review。
      証跡: 20261114-contract-baseline-inventory deliver、WS285/1140params/578入口/590原本hash/36tool tests/隔離6smokes。formal性能は未実施の準備受入。
- [x] T2: Rust binary codec と frame-inspect を独立実装し、旧 codec と比較する（W1a）。
      対象: `crates/protocol`, `crates/sodactl`, `fixtures`（新規） / research A1、evidence/protocol-fixtures.json
      依存: T1
      AC: AC1, AC3, AC16
      点検: codec/CLI は担当 work の taskcheck。
      証跡: 20261114-binary-frame-compat / 6eecc0b、decode288/encode12、crates/protocol/src/lib.rs、今回の隔離frame smokeもpass。
- [ ] T3: terminal core/PTY の採用試験と adapter を OS ごとに実装する（W1b）。
      対象: `crates/terminal`, `crates/pty`（新規） / research A6〜A10
      依存: T1, T2
      AC: AC5, AC13
      点検: terminal/PTY は担当 work の taskcheck。
      部分証跡: 20261114-terminal-core-adoption、有限入力state adapter/width6と11/non-reflow/read-only両buffer/checkpoint。全体217tests/外部13smoke/独立最終review0。追加20261114-terminal-attributes-modesで92case各87一致/5query残差を段階受入（全体227tests/外部13smoke/最終review0）、無期限live/ANSI wire/query/metadata/images/PTY/OS実機が残るためT3は未完了。
      続き: 20261114-terminal-query-metadataでfinite query/metadataを段階受入。133×2 active projection/応答/metadata、50path、context/notify/checkpointを検証済み（全体242tests/外部13smoke/独立最終review0）。engine予備比較20261114-terminal-engine-memoryの72trialでは履歴5000×32端末でRust約525MiB/旧Node417〜424MiB。20261114-terminal-compact-cellsで16byteへ切替、32履歴端末PSS約525→361MiB（旧比0.688）、richも約564→405MiB。serde330/既存133×2/50pathとnative142を検証。20261114-terminal-response-roleで明示Owner/Replicaを幅と独立に追加し、元133case×両幅の両buffer/metadata一致・応答抑止/復元/resetを検証。20261114-pty-linux-adoptionでLinux opt-in raw adapterの実TTY/制御端末/非UTF8 byte往復/pixel/逆圧/TERM-KILL停止/FD回収を独立検証。正式性能とlive/UTF8 decoder/応答役割の製品結線/ANSI/PTY統合/他OSは引き続き未完了。
- [ ] T4: NDJSON host、Node resolver、停止/逆圧/承認/scope を実装する（W2a）。
      対象: `crates/extension-host`（新規） / research A2、A11〜A13
      依存: T1, T2
      AC: AC6, AC8, AC9
      点検: protocol/process/承認は担当 work の taskcheck。
      部分証跡: 20261114-extension-host-controller / c22fee4、controller libraryのapproval/scope/recheck/UUID/epoch/restart/有限pump/保存追跡を独立検証。全体206tests/外部12smoke、最終must1修正/再review0。20261114-linux-process-spawn-ownershipでstd Child生成直後から所有し、3pipe登録失敗の全stageと修正前配置の負対照、所有失効/FDを検証。実サービス/長時間async adapter、package/製品server結線は後続で、部分成功だけでは全体ACをチェックしない。
- [ ] T5: manifest1互換と native manifest2 の inert 導入/配布を実装する（W2b）。
      対象: `crates/plugin-package`, `examples`（新規） / research A14、design「native 拡張パッケージ」
      依存: T4
      AC: AC7, AC8, AC9, AC17
      点検: パス/権限/整合性/配布は担当 work の taskcheck。
- [ ] T6: domain/persist/auth/read-only transport を段階実装する（W3a）。
      対象: `crates/domain`, `crates/persist`, `crates/server`（新規） / research A3〜A5
      依存: T1, T2
      AC: AC2, AC3, AC8
      点検: 状態/保存/認証は担当 work の taskcheck。
      部分証跡: 20261114-session-domainで純粋schema1文書境界、329case/関連schema/正規化と予算を実装。2JSON境界差は明示拒否。保存IO/復元/domain mutation/auth/HTTP/WSは未結線でT6未完了。
- [ ] T7: PTY/terminal の mutation、再接続/所有権/更新機能を統合する（W3b）。
      対象: `crates/server`, `crates/terminal`, `crates/pty` / research A3〜A10
      依存: T3, T6
      AC: AC1, AC2, AC3, AC5, AC15
      点検: 状態/PTY/更新/認証は担当 work の taskcheck。
- [ ] T8: agent/graph/usage/ask/display/schedule/workspace/remote を service ごとに移植する（W3c）。
      対象: `crates/server` 内 service ports（新規） / design E11、research A19
      依存: T4, T5, T7
      AC: AC1, AC3, AC8, AC16
      点検: 状態/protocol/安全を担当 work の taskcheck。網羅性は全体 review。
- [ ] T9: CLI/TUI の機能群を移植し、既存機能表へ対応付ける（W4）。
      対象: `crates/sodactl`, `crates/tui`（新規） / research A7、design E11
      依存: T3, T6, T7, T8
      AC: AC4, AC5, AC17
      点検: terminal/操作/レイアウトは担当 work の taskcheck。
- [ ] T10: native desktop core/UI と必要時 WebView host を実装する（W5a/b）。
      対象: `crates/desktop-core`, `crates/desktop-ui`, `crates/webview-host`（新規） / research A15、A16、A18
      依存: T1, T6, T7
      AC: AC10, AC11, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 権限/状態/入力/レイアウトは担当 work の taskcheck。実 OS UI は test/review。
- [ ] T11: native メディア操作と Python 音声接続を実装する（W5c）。
      対象: `crates/media`（新規） / research A17、A18
      依存: T10
      AC: AC10, AC12, AC-I2
      点検: lease/取消/権限/資源終了は担当 work の taskcheck。
- [ ] T12: 統合/OS実機/性能/配布/移行切戻しと文書を検証する（W6）。
      対象: `tools/perf`, `docs/migration`, OS検証台帳（新規） / design「性能予算」「段階」、research A8〜A10
      依存: T5, T8, T9, T10, T11
      AC: AC13, AC14, AC15, AC16, AC17
      点検: 更新/状態に taskcheck。実地 smoke/関係 E2E/最終独立 review と修正再reviewを省略しない。
