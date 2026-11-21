# 構造設計 · ペイン内CLIのWebプレビュー起動

## 責務と依存

| 場所 | 責務 |
|---|---|
| `crates/protocol/src/pane_invocation.rs` と `web_preview/pane_open.rs` | ペイン専用メソッドと閉じた入出力。通常ペインのpane/run付き封筒を使う。 |
| `crates/sodactl/src/web_preview.rs` と `pane_invocation.rs` | 引数の一意選択と要求一回の送信、応答の検査と終了。ブラウザー向け経路へ切り替えない。 |
| `crates/server/src/runtime/pane_invocation/{preview.rs,../pane_invocation.rs}` | 一回の接続の生存、入場枠、短い受付と長い待ちの切替、応答の物理送出。 |
| `runtime/panes/hub.rs::preview_invocation` と `preview.rs::Registry` | 既存capability、同じrun・候補世代・表示元・担当ヘルパーを使う短い予約。 |
| `runtime/panes/preview/preparations/{../preparations.rs,offers_state.rs,transfer.rs}` | 未受理と受理済みで共通の依頼表、作業・起動情報・読取りと受理・上流の権限。 |
| `web/src/components/PreviewViewer.vue` | 現行の選択表示で外部依頼を観測し、ビューと開閉を管理する既存経路。 |

```mermaid
sequenceDiagram
    participant CLI as ペイン内CLI
    participant Socket as 対象機器のpane.sock
    participant Hub as 対象機器の依頼表
    participant Helper as ブラウザーPCのヘルパー
    participant Vue as 表示元のVue
    CLI->>Socket: 対象paneとrunの資格、候補世代、表示先
    Socket->>Hub: 生存ゲートで一件予約
    Hub-->>Socket: 一件の受理待ちを返す
    Helper->>Hub: 作業取得と起動情報の登録
    Vue->>Hub: 現行依頼の起動情報と期待UUID
    Helper->>Hub: 現行UUIDの読取り完了
    Vue->>Hub: 同じ依頼の受理
    Hub-->>Socket: 受理通知
    Socket-->>CLI: 現行の受理結果を物理送出
```

図は論理的な相手を示す。Bを選択した場合、VueとヘルパーはAの管理WSで現在の機器スコープと物理接続IDを使い、AがBのTerminalClientへ実OpenSSHで転送する。BのHubだけが候補・run・元ペインソケットを所有する。現在のBのSSHが切れた時点でAの機器WS、Bでの作業・受理・上流・ペインへの成功出力を失効させる。Aの直接の管理WSと依頼はそのB接続に所属しない。

## ロックと失効

- 受付は `preview_invocation` の現行ペインとcapabilityを確認する。元ソケットの一回の生存ゲートを使い、予約が既存の依頼IDを発行する。短い操作専用の `Clients::while_running` と `BindingRun::lock_current` を取ったまま、`BindingScope` の長い依頼用の予約には入らない。予約は既存の `BindingScope::publish_preview_*` を使い、現行スナップショット、表示元とヘルパーのWSのグループ、候補と同じrunの順で照合する。[調査 R2](research.md)
- その内側で、未受理のペインソケット接続ゲート、担当ヘルパーの割当て、該当依頼のゲートを確認する。まとめactive応答は元接続を省く受理済み依頼と、未受理で元接続が必要な依頼を同じ規則で組み立てる。管理WSの元接続は従来と同じWSグループの資格と物理actorを使う。ロック内でI/Oを待たない。物理書出し直前の `try_write` は既存の保護された非ブロッキング呼出しを使う。
- 元ソケットの受付タスクがEOF、切断または期限で終了すると、生存ゲートを閉じる。保留中に閉じたゲートでは予約・作業取得・起動URL・読取り・受理・上流接続の出力が成立しない。受理してからは既存の表示元と担当ヘルパーの寿命に揃える。元CLIの返信だけは引き続き元ソケットの生存と現行runを要求する。
- 受理待ちの専用枠は16。依頼表全体は既存の16を共用する。ペインソケット担当が型の閉じた起動要求を受信後、Hubへ予約を送る前に専用枠を獲得する。満杯なら予約を入れずに終了する。獲得後すぐに短い受付枠を返す。ペインソケット担当は結果の物理送出、EOFまたは期限で接続を閉じるまで専用枠を保持する。Hubや他のペインの待ちを止めない。応答を待つfutureやソケットを無制限に残さない。

## 壊れ方の検証

確定前と確定後の元接続切断は別々の依頼で起こす。各試験内のCLI・表示・転送では同じ依頼IDを照合する。前者ではその時点で成立した旧結果・iframe・上流をそれぞれ回収し、後者では元ソケットの出力だけが失われても表示を維持する。物理返信の未送出と一部送出済みを別々に起こし、完全な成功JSONが届かないことを観測する。候補の世代変更、認可済みアプリ200の前後、表示元WSとB-SSHの物理切断、同じrunで別候補を開く場合を区別する。既存管理WSからの準備と同じ16件枠で競合させ、長期待機で短いペイン操作を保留しないことを確かめる。
