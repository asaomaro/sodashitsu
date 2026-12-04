# 会話の作業先とメモの構造設計

## アーキテクチャ概要

通常CLI・TUIは同じ通常HTTP契約を使う。HTTPは認証とワイヤ形式を検査し、Brokerが確認IDの発行・受付・失効を所有する。実際の公開は既存の固定・メモのトランザクションに委ねる。画面やCLIプロセスの寿命と、送出済みI/Oの寿命は独立している。保存されるのは既存の固定文書とメモ本文で、確認IDと操作の結果記録はメモリー内に留まる。[設計](design.md) [D3–D4](decisions.md#d3-既存の権限と実体の証明を短命な確認idへ束縛する)

## コンポーネントと依存関係

| コンポーネント | 所有する責務と依存 |
| --- | --- |
| protocol | `crates/protocol/src/{work_binding,work_memory}.rs` に通常HTTP用の要求・応答の型と厳密なエンコード・デコードを置く。既存のScope、名前、本文、内容版とハッシュを再利用し、通常HTTPの接続・確認ID・操作・版・本文の相関を検査する。担当ペイン用MCPと共用する操作型はその意味を維持し、通常の認証情報は専用のワイヤ型に持たせる。[A1・A6](research.md#実装アンカー) |
| 通常HTTPアダプター | `runtime/http/work.rs` と `work/memory.rs` が通常Cookie・Host/Origin・上限・エラー応答を担当する。認証済みの `CallerGrant` と型付き要求をBrokerへ渡す。旧形の無確認の変更を通す経路は残さない。ブリッジと担当ペイン用MCPの入口は従来の権限境界を維持する。[A2・A9](research.md#実装アンカー) |
| Brokerと確認IDの表 | `runtime/work_binding/mod.rs` のBroker内部に確認IDの保持・整理を閉じ込める。 `BindingScope` で実runと報告版、`Project` で設定世代とPJ実体、`CallerGrant` で発行した通常セッションと必要に応じた管理接続を照合する。用途と固定版は確認記録に含める。公開処理には捕捉済みの証明を渡す。[A3–A4](research.md#実装アンカー) |
| 既存の固定・メモの公開 | 固定の `transaction.rs`、`storage.rs`、`document.rs` とメモの `memory.rs`・専用ディレクトリ処理が固定版CAS、本文CAS、原子的公開、失敗時の効果判定を所有する。writerとStateFiles poolを再利用し、通常の変更を `PreparedWrite::commit_with_publication` に結線する。保存開始の別経路や操作ジャーナルは作らない。[A3–A5](research.md#実装アンカー) [P23](primary-notes.md#L48) |
| 通常CLI | `crates/sodactl/src/workspace.rs` の通常分岐に `binding` と `memory` を接続する。引数・標準入力の検査、`Server` の通常認証HTTP、共有応答検査、標準出力/標準エラーと終了コードの変換を担当する。 `connection_id:null` と同じ通常セッションにより、別プロセスのprepareと明示confirmを結ぶ。[A6](research.md#実装アンカー) [CLI契約](design.md#通常cli) |
| 通常TUIの本機能モジュール | 通常tabに固定・候補・確認・メモ一覧・読取/編集・記録の状態を持つ独立したモジュールを設ける。接続側アダプターは管理WSの実IDとセッション、現在の `SessionDocument`、既存の有界HTTPを使う。 `Signals` 側の本機能状態が画面外でも送出済みジョブと記録を所有し、画面側は表示・編集中の入力・読み取り要求を所有する。[A7・A9](research.md#実装アンカー) |
| TUIの編集・入力・端末復帰 | 既存Editorと安全描画へ利用ごとの容量を渡す。メモは256 KiB、PJファイルは512 KiB。 `input.rs` と `input/extended.rs::ExtendedKey` でプレーンキーとCSI-uの開口・編集・貼付を扱い、`interactive.rs` と通常tabが入力を隔離する。 `view.rs::Controls` の固定表示とSSH側で通常ローカル操作を起こさない。終了時は既存の同run再描画・ACKを使う。[A7](research.md#実装アンカー) [P22](primary-notes.md#L46) |

## データと寿命

- **通常HTTPの値**。元workspace・pane・runと接続IDを共通にし、用途別の必須項目と正確な応答形はdesignの表に従う。例えば `check` は `action:"check"`、元の4項目、`context_id`、`intent:"memory"`、対象workspaceと現在の固定版の照合まで共有デコーダーに含める。CLIとTUIで厳密さを分岐させない。[HTTP契約](design.md#通常http)
- **確認記録**。UUIDをキーとして、owner・接続・元Scope・捕捉した証明・用途・期待固定版と必要な `Project` を保持する。一覧や本文は保存しない。単調時計で5分、全128件・セッション16件。発行・検索時に期限、`CallerGrant::owner_current` と `ConnectionGrant::owner_current` を調べ、失効済みをlookupより先に除去する。既存の接続側の観測をLinux製品で使える範囲へ開く。整理がアイドルセッションの最終利用時刻を更新しないようにし、巡回タスクを増やさない。表のロックは件数・検索・追加・消費を直列化する短時間に限り、Hub・ディスク・await・公開中には持たない。[確認IDの契約](design.md#確認idと受付) [P23](primary-notes.md#L48)
- **受付済みジョブ**。設定・解除の受付は、元・用途・期待値の一致と処理枠確保の後に確認IDを一回だけ取り出す。メモの同じIDは有効期間内の同一固定版で再利用でき、書込みごとに明示操作と本文CASが必要。枠を取ったジョブは必要な証明を所有する。期限切れ、確認表の整理、HTTP側の応答待ちの終了で採取済みのI/Oを再開・再送しない。サーバー終了時は受付を閉じて表を空にし、既存drainで受理済みI/Oを終結させる。[確認IDの契約](design.md#確認idと受付) [P3](primary-notes.md#L9)
- **TUIの保持状態**。読取りは画面の世代で取り消し、送出済み変更は最大1件のジョブが要求本文と結果待ちを所有する。直近4件の結果記録は本文を持たず、元、対象、接続、確認ID、固定版、名前、期待版、送出本文SHA-256、画面・編集版と結果種別を持つ。確認IDは送出済みジョブから採用判定中の状態と結果記録へ引き継ぎ、同じIDのcheckと画面の再検査が終わるまで保持する。checkは最大1件の既存採用処理に属し、画面が退役したら現画面への採用だけを中止する。下書き最大1文書の原文と編集後の本文は各256 KiB、現在の観測用本文は別に最大1件256 KiB。接続・対象の交代で下書きを読み取り専用に退役し、確認IDや表示されたUUIDが後で一致しても権限を復活させない。[TUI仕様](design.md#通常tuiの振る舞い)

## 主な処理の流れ

```mermaid
sequenceDiagram
    participant C as 通常CLIまたはTUI
    participant H as 通常HTTP
    participant B as Brokerと確認表
    participant S as HubとPJ実体
    participant W as 既存writerと永続処理

    C->>H: 元・用途・期待固定版でprepare
    H->>B: 通常セッションと型付き要求
    B->>S: 元会話の報告版と必要なPJの証明を捕捉
    B->>W: 保存済み固定版を照会
    B->>B: 応答を上限内に符号化し確認IDを登録
    B-->>H: 型付き準備結果
    H-->>C: HTTP応答（共有契約で検証）
    C->>H: 明示操作で設定・解除またはメモ保存
    H->>B: 確認IDと型付き要求
    B->>B: 失効整理・owner/scope/接続/用途/期待値照合
    B->>B: 枠確保・設定と解除の一回消費
    B->>S: 捕捉済みの元・接続の現在性、設定/メモだけPJを再検査
    B->>W: 証明と期待版を持ったジョブを渡す
    W->>W: 固定版・本文版を照合し短い公開guard内でrename
    alt 確定応答が検証できた
        W-->>B: 型付き確定結果
        B-->>H: 処理結果
        H-->>C: HTTP応答（共有契約で検証）
    else 効果を確定できない
        C->>H: 設定/解除は現在固定を明示再照会
        Note over C,H: メモ保存だけは同じ固定の有効性を確認後、同名メモを再照会
        H->>B: 型付き再照会
        B-->>H: 現在の型付き観測結果
        H-->>C: HTTP応答（共有契約で検証）
    end
```

設定候補またはメモ対象を含むprepareでは、登録前に設定パスを含む応答全体が64 KiB以内に収まることを確認する。パス無しのprepareとcheckは通常の1 KiBを守る。表には確認時の証明を登録し、後から別PJを取り直して置き換えない。解除の準備と受付はlive run、同じ報告版と報告状態、消す固定版を照合する。古い固定のPJ証明を要求せず、報告がない・終了した・古くなった固定も照会した版で明示解除できる。[HTTPと確認IDの契約](design.md#インターフェースとデータ構造)

通常の固定・メモ変更では、実体検査を済ませた `crates/persist/src/atomic.rs::PreparedWrite::commit_with_publication` が一回限りの実renameを短い公開guardへ渡す。 `Source::with_workspace_epochs` でSourceを一回だけ取得して元のスナップショットと元の設定世代、および設定・メモだけは捕捉した先の設定世代を確認し、その内側をClients/Authのセッション・実接続、run、報告gate、renameの順に合成する。 `BindingScope` のruntime内専用の補助手順に既存のgateの所有を保ち、Sourceを内部取得する `publish_report` / `publish_report_for_session` を外側のSource guardへ直接入れない。認証guard内で `CallerGrant::check` などの認証の再取得も行わない。ファイルの読取り・名前空間の実体検査・確認IDの表ロック・awaitは短い公開guardの外で扱う。解除には先の設定世代・PJ実体を要求せず、元の設定世代・live runと確認した報告版を同じ経路で保護し、未報告・終了の現在状態そのものを拒否理由にはしない。[P23–P24](primary-notes.md#L48)

メモ保存の明示操作は通常CLIの `write` または、元・先・名前・期待版を表示したTUIの `Ctrl+S`。TUIの設定と解除は別のキー入力として届いた単独 `y` を必要とする。保存の検証済み応答は同じ画面・編集・物理接続と、同じIDの `check` が一致した場合だけ基準版に採用する。再読取りは現在値を表示し、送出済みの効果を帰属させない。編集中への採用は明示操作とし、元の画面を閉じた後の新しい端末入力は最新描画とACKを待つ。[TUI仕様](design.md#通常tuiの振る舞い) [異常系](design.md#エラー処理と所有)

## 構造上の判断

- 確認IDの表は受理前の対象交代を閉じるための一時状態で、既存の実体証明・保存・認証の所有者へ制御を渡す。クライアントから見える不透明なUUIDだけで権限は成立せず、生の会話ID、物理ハンドル、Cookieは応答に出ない。[D3](decisions.md#d3-既存の権限と実体の証明を短命な確認idへ束縛する)
- 一回限りの固定操作と再利用可能なメモの範囲を用途で区別する。これにより担当ペイン用MCPと既存PJファイル/Gitの責務を維持したまま、メモの一覧から版付き保存まで同じ固定を使える。応答喪失は既存の効果判定と明示再照会で扱い、永続状態や新しい実行結果ストアを追加しない。[D1・D3](decisions.md)

## tasks への申し送り

| 作業 | 完成時に確認する境界と依存 |
| --- | --- |
| **T1 共有契約とサーバーの確定処理** | protocol、通常HTTP、Broker、実run・報告・PJと既存writerの結線を一体で検証する。確認前後の交代、ABA、同一IDの並行消費、期限・失効、公開guardが実renameまで続くこと、古い固定の解除、ファイル実体保護を扱う。既存の `http/work/{binding_tests,memory_tests}.rs` と `scripts/smoke_pane_invocation.py` のHTTPヘルパーを現行の確認付き要求へ更新し、既存のscope・再起動・実体差替えの回帰基線を維持する。ブリッジのBroker拒否と担当ペイン用の独立した操作型は必要な内部入口で維持する。T2とT3の入力になる。[A1–A5](research.md#実装アンカー) [P23–P25](primary-notes.md#L48) |
| **T2 通常CLIの一連操作** | T1を使い、同じ通常セッションの別プロセスで状態取得から確定・メモの作成/更新・再照会まで通す。厳密な応答、成功/失敗の出力先、終了コード、明示した完全ID・版、担当ペイン用権限との境界を検証する。[A6](research.md#実装アンカー) |
| **T3 通常TUIの一連操作** | T1を使い、両通常起動に画面・実接続・送出済みジョブ・編集を接続する。プレーンキー/CSI-u、固定表示側のconsumer、貼付、遅い応答、保持・採用、描画ACK後の実runへの復帰を検証する。[A7](research.md#実装アンカー) [P22](primary-notes.md#L46) |
| **T4 配布経路の結合検証と手順** | T1〜T3を固定配布pairにまとめ、実TTY/PTY、実report-hook、実ファイルと再起動で一巡する。通常PJ/Git・入力・担当ペイン用MCPの回帰、実負対照と保存済み正例、コミット済み別worktreeのスモーク、利用手順を担当する。[A8](research.md#実装アンカー) [受入基準](design.md#受け入れ基準との対応) |
