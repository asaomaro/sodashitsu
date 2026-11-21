# 構造 · 会話の引き継ぎCLI

## 実行経路

```mermaid
flowchart TD
    CLI["sodactl work handoff"]
    C["既存のTLS・認証クライアント"]
    A["Aの通常ログインと現在の報告"]
    B["Aで発行された現在のBの選択Scope"]
    P["同じBに属する設定済みPJ"]
    WSA["Aの通常WS"]
    WSB["同じBの端末WS"]
    Prepare["Aの書き出しを開始しBの受領IDを得る"]
    Read["Aから現行の原文・メモを一片ずつ読む"]
    Write["Bへ元の順序で一片ずつ送る"]
    Confirm["最後の片の後にAの報告・runを再確認"]
    Archive["Bで受領アーカイブを公開"]
    Register["Bで同じ受領を標準履歴へ登録"]
    Early["CLIの受領ID取得前のエラー"]
    Outcome["CLIが受領場所と確認済みの各効果をまとめる"]
    Output["CLIが単一JSONで終了"]
    CLI --> C
    C --> A --> WSA
    C --> B --> P --> WSB
    WSA --> Prepare
    WSB --> Prepare
    Prepare --> Read --> Write --> Confirm -->|現在の報告が一致| Archive
    Prepare -->|受領IDの取得前に中断| Early
    Archive -->|確定した受領を保持| Register
    A -->|拒否| Early
    B -->|拒否| Early
    Early --> Output
    Write -->|受領IDの取得後に中断| Outcome
    Confirm -->|中断| Outcome
    Archive -->|拒否または結果不明| Outcome
    Register --> Outcome --> Output
```

## 責務

- `sodashitsu-protocol::agent_transfer` が現行マニフェスト・受付の相対名・片の大きさ・登録状態を共有する。受信の上限・ID・結果の形はこのモジュールのサーバー側定義と同じ値で検査する。
- `sodactl::client` と `sodactl::machines` の共通のHTTP処理で、接続先のTLS、通常ログイン、現在機器の世代と物理接続を確認する。会話CLIはこれを使ってAの正確なrun・報告と、Bの現在の選択およびPJを捕捉する。
- WSはReqwestによるHTTP1 Upgradeと既存のTungsteniteで開き、認証・サブプロトコル・フレーム上限を共有する。送受のIDと期限を接続別に保持する。機器側は開始に使う選択ペアを所有し、再発行を行わない。
- CLIの転送処理は書き出しと受領の順序を管理する。一片だけを検査・転送し、応答確認位置とSHA-256を進める。最後の片を転送した後にAの現在報告とrunを照合し、一致して初めてBに公開確定を送る。ワーカー所有、PJアーカイブの作成、標準履歴の重複・原文検査、公開の確定は既存サーバーが担当する。
- 個々の書込みを試みた時点と受け取った確定結果をCLIの進行状態に残す。受領IDの取得前には工程の拒否を報告し、取得後は受領場所を持つ結果にする。BのWSは最後に応答した受領のID・PJ実体・マニフェストを1件保持し、登録時に照合する。CLIが最終状態を一度出力し、WSは一連の操作の終了で破棄する。

## 検証の対応

- AC1、AC2は `smoke_agent_import.py::session_pair` のA/B、 `smoke_agent_export.py::report` の元会話、 `smoke_agent_install.py::read_history` の参照方法を使う。公式CLIの出力と、選択されたBのアーカイブ・標準履歴を別に観測する。
- AC3はAのrunと報告、Bの世代とPJが変わる地点を実CLIまたは実接続の観測で固定する。別の選択先への自動継続を検出する。
- AC4は `agent_import_ws.rs::import_openssh_fixture_backend` と `agent_import_ws/install_backend.rs` の計測Bを起点とする。受領確定の受付前の物理切断、受領公開直後の応答喪失、標準履歴配置後の応答喪失の3境界を別々に止め、CLI結果と再選択したBを照合する。後者2件ではCLIのB側WSだけを閉じ、元の物理OpenSSH接続で読取りを続ける。
