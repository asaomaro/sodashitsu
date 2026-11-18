# レビューガイド: actual agent observation runtime

## 変更概要 / 目的
現在のsessionから、選択したowned pane/runの担当と限定的な画面推定を読む。実入力許可やモデル準備完了を作らず、軽量な明示要求型の観測をサーバへ接続した。Nodeの初回引継ぎ/互換readerは無い。

```mermaid
flowchart LR
 C[Cookie / strict 3UUID] --> B[actual Context / Source binding]
 B --> A[finite admission lease]
 A --> H[Hub actual Slot / run]
 H --> O[PTY owner / foreground / screen revision]
 O --> W[owned finite blocking Probe]
 W --> P[actual settlement / current checks]
 P --> D[fixed scalar DTO / HTTP]
 S[stop] --> O
 S --> R[one retained completion waiter / pane]
 O --> R
 R --> J[actual PTY and IO completion]
```

## 重要ポイント
- `runtime/agents/{binding,resources}.rs`: actual caller/target Context、現在のSourceとexplicit PJ epoch。global2/8秒開始、Work/Closure/owner Ticketが実IOと採用までStateFilesと枠を保持する。論理取消・期限は実settlementの代用にならない。
- `runtime/panes/{agent_jobs.rs,owner/observation.rs}`: 実Slot/run照合、owned Probe/active有限Screen。ownerはIO中もTTY/input/resize/stopを処理し、同時1/runと250ms、revision/foreground/current binding/closing/deadlineを採用時に照合する。pinの更新/解放はSource guard外、scalar採用guard解放後にreceiverをwakeする。
- `runtime/panes/{stop_jobs.rs,hub.rs,topology.rs}`: stop/acceptanceは同じatomicで仲裁する。実停止waiterはHubを塞がず、callerが消えても残る。削除/Close・閉鎖Info/renderは未終結観測をHubでawaitせずBusy。全体stopは全handleへ先に伝えてから実終結を待つ。
- `runtime/http/agents.rs`と`runtime/{mod,http,transport}.rs`: 同一ContextをSharedへ必須結線し、strict raw JSON/2KiBと4KiB DTO、固定AgentFailure wrapper。ownerを失ってもglobal physical IO drainの前にauth/namespaceを解放しない。
- 内部closingは外部stop watchとは別の実状態。worker completion分岐から最終採用まで伝え、kernelがまだliveでも旧担当を返さない。

## 検証と境界
通常server397unitと実process scenario1、正式committed外部release94unitと同scenario1が成功。42logical46variantを個別build/namedFAILED/exact復元した。詳細はtest-resultと生log。scopeはbackend/runtime/API、Vue/DOM/focus/IME/PTY伝播・他OS/正式性能・実モデルは未受入。兄弟03-ui/親と上位migration台帳へ引き継ぐ。
