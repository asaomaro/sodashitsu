# 構造設計 · 選択SSH先のGit閲覧

## アーキテクチャ概要

既存のWeb、Aのrelay、BのGit brokerがそれぞれの資源を所有する。取消でWebの待機が終わっても、既に受理したSSHのOPENや起動したGit子の後始末は所有者が続ける。保証範囲は既存の設計と決定記録に従う。 [design](design.md) [D2](decisions.md#d2-設計の所有境界を確認してから四タスクへ分解する)

```mermaid
sequenceDiagram
    participant W as Web Git dialog
    participant A as A relay job
    participant H as B bridge HTTP
    participant G as B Git broker
    participant C as Git子
    W->>A: 選択scope・物理接続で読取り
    A->>H: OPEN・固定POST
    H->>G: terminal actorとcaller
    G->>C: 現在PJを固定して実行
    alt 同じ所有のまま完了
        C-->>G: 読取り結果・回収
        G-->>H: PJ・caller・actor再確認後の結果
        H-->>A: 有界HTTP応答
        A-->>W: pin再確認後の応答
        Note over W: state・pane status確認後に採用
    else 待機取消または接続失効
        W-->>A: observer消滅または物理接続交代
        A-->>H: 完全Closeまたは物理終了
        H-->>G: HTTPの受け手消滅またはactor失効
        G->>C: cancel、wait、settledまで枠を保持
        Note over A: stream退役または物理ownerの回収まで保持
    end
```

## コンポーネント / モジュール

| 所有者 | 責務と依存 |
| --- | --- |
| Web | 選択scope・物理binding・client epochにGit画面を束縛する。選択と結果世代、state、pane status、閉鎖時のフォーカスを持つ。HTTPは既存 `MachineTransport` を使う。研究A3。 |
| A relay job | 通常ログイン・pin、限定されたGitのHTTP経路と応答を確認する。受理後のOPEN、stream、送信取消、退役を所有する。研究A2。 |
| B bridge HTTP | 現在のterminal actor、経路、チャネルを確認して通常Git HTTPへ渡す。完全Closeを下流の待機取消へ結ぶ。研究A2。 |
| B Git broker | `Local(CallerGrant)` または `Bridge { caller, actor: WeakActor }`、`InspectionBinding`、Gitの子と共通2枠を所有する。設定PJと物理actorが現在であることを検査する。研究A1。 |

## インターフェース / データモデル

- T1で四経路の完全一致と本文上限、Git固有のstatus/code判定を通常Git HTTP側の共用入口に置く。T2はBのallowlist、Aの許可・read-only分類・応答検査から参照する。`git-read-v1` はBのHelloとWebの型に通し、Aは本人のpinで広告を確認する。
- 完全Closeの明示監視が必要なら、`dispatch::serve` が `MuxStream` をHTTP IOへ移す前に、そのチャネルの観測ハンドルを採取する。ハンドルはclone可能な内部値で、mux共有状態、channel ID、既存 `Signals::peer_end` を参照し、IOと所有枠は持たない。`ChannelKind::Http` のrouterの `Admission` にだけ持たせ、`dispatch::admit` がterminal actorと四経路を確認した後、その要求の `next.run` と完全Closeを競わせる。一つのGit HTTPチャネルで監視するfutureは一つ。そのチャネルのWS observerや `when_closed` を併用しない。 [研究F7・A2](research.md#判明した事実)
- Webのownerは接続確認関数を取得時に保持する。`Client.currentPaneStatus` は任意の確認関数を受け、既定は現行のローカル確認。Gitは同じ関数を結果採用と閉鎖時に渡し、status要求の前後で使う。フォーカスの所有をHTTPやbrokerへ渡さない。 [designの入力と型](design.md#インターフェース--データ構造)

## 処理フロー / シーケンス

- AでOPENが未決定の間にobserverが閉じても、発行済みのOPENの応答はrelay jobが引き取る。成功時はHTTPデータ送信前にstreamを閉じ、失敗時も既存のOPEN失敗時のdrainを確認する。active中は `abort_unsent` → stream drop → `retired` または `physical_drained`。結果のoneshotが閉じても、この確認までjobの枠は残す。
- Bは既存IOで完全取消を扱い、追加の明示監視は使わない。方向別HalfCloseでは通常の応答を維持し、Aの `abort_unsent` → stream dropによる完全取消ではHTTP handlerの受け手が消え、brokerの `reply.closed()` がcancelを起こす。brokerはOperationPoolのwaitとsettledを終えてからGit枠を戻す。HTTP側の待機終了やAのチャネル退役を、Bの子回収完了の根拠にはしない。実mux・実子の確認と監視撤去の根拠は [D8](decisions.md#d8-正しい完全取消では既存ioが子を回収するため監視追加を撤回する) に記録した。
- PJ/ownerの再検査は既存のSource → files recordsの順を保つ。actorとmuxの現在性は短い確認とし、brokerのPJ検査・IO・awaitをそれらのロック下で行わない。 `with_attachment` を使う箇所からactorのwatch検査へ再入しない。Webでは受信結果をstate / status確認まで保留し、閉鎖時の遅延確認でも別のフォーカスへ移ったら復帰処理を止める。 [既存のロック順](../../../crates/server/src/runtime/files/inspection.rs#L30) [actorの再入制約](../../../crates/server/src/runtime/bridge/dispatch.rs#L287)

## 設計判断

- 現行の四読取りを同じbroker経由にするとPJ固定、子の回収、枠共有を保てる。operator専用のrun所有や別runnerを一般Webへ持ち込む理由はない。BのPJ世代は各要求に閉じ、Webは観測した表示対象の変化で要求・結果・復帰を失効させる。 [D2](decisions.md#d2-設計の所有境界を確認してから四タスクへ分解する)
- T2の冒頭では、T1のbrokerに既存muxから四経路を通し、明示監視を加える前に停止点のあるGit子で、HalfCloseでは通常応答でき、完全Closeでは期限前にBの待機とGit枠が解放されるか確かめる。同じactorの別チャネルを維持する。既存IOで完全Closeの取消が保証できない場合だけ、上記のGit専用観測を加える。Webの遅延応答試験は別に、結果とフォーカスの破棄を証明する。 [designの取消条件](design.md#ab間の取消と結果の所有)

## tasks への申し送り

- T1 → T2 → T3 → T4。T1は `http/files{.rs,/git.rs}`、`git_history/broker.rs` と関連試験を所有し、Git経路・エラーの照合入口をT2へ渡す。T2は `http.rs` の中継エラー振分け、`http/machines/relay.rs`、`machines/proxy.rs`、bridge、machinesのcapabilityに加え、Webの `machine-model.ts` と `machine-scope.ts` の能力型とtransportを所有する。
- T3は `client.ts`、`WorkspaceSession.vue`、`WorkspaceGit.vue` と画面の関連試験を所有する。T2の能力型を利用して入口と結果・復帰を接続する。T4は隔離OpenSSH/Git fixture、配布ブラウザーのE2Eと受入、利用文書を所有する。
- T1の認可と子回収、T2の取消と中継・capability、T3の対象とフォーカスはタスクごとに独立点検する。T4の配布E2Eと文書は全体の独立点検に含める。 [PJ規約](../../../AGENTS.md) [実装アンカー](research.md#実装アンカー)
