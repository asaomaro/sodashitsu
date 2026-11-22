# 構造設計 · RustによるPython音声ワーカーの所有

```mermaid
flowchart LR
    CLI[soda voice synthesize] --> Worker[Rust音声ワーカー]
    Worker --> Group[既存のChildGroup]
    Worker --> Codec[有界なNDJSONとWAV検証]
    Codec --> Python[固定版Python親]
    Python --> Inference[Python推論子]
    Inference --> Core[導入済みVOICEVOX CORE]
    Inference --> State[指定した独立のdata]
    Codec --> Output[検証したWAV]
```

- `runtime::voice` がLinux用の設定と所有ワーカーを提供する。Rust側の所有ワーカーは一つの固定版、1本ずつの標準入出力、1件の要求を持つ。通信エラーや期限後はその接続を閉じる。CLIは同じ通常ライブラリ入口を呼ぶ。
- `ChildGroup` を起動時から親の回収まで持つ。Linuxプロセス群へ送る終了は既存の所有処理で行う。出力管から完全な1行を取り、準備時と合成時で上限を選ぶ。成功応答のUUIDとWAVを確認してからCLI出力へ渡す。
- 通常の終了では標準入力を開いた状態でPythonにshutdownを送り、終了状態を待つ。中止・期限・異常時は標準入力を閉じてリースを撤回する。どちらも期限後は現行プロセス群を終了し、返却前に回収を待つ。回収が設計上の期限を超えた場合は回収未完了を返し、所有した回収を続ける。
- 資産の配置は固定版のファイルとライセンスを保存する。CORE、辞書、モデルの導入と新規のdataパスは設定としてRust側が渡し、Pythonは通常APIから使う。

```mermaid
sequenceDiagram
    participant C as CLIまたはRustの呼出し元
    participant R as Rustワーカー
    participant P as 既存Python親と子
    C->>R: 現行のCORE設定で開始
    R->>P: CONFIG
    P-->>R: readyと起動版
    C->>R: 連続する合成要求
    R->>P: 要求IDとsynthesize
    P-->>R: 同じIDのバイナリ応答
    R-->>C: 検証済みWAV
    alt 正常停止
        R->>P: shutdown
    else 途中で中止・期限・異常
        R--xP: 標準入力リースの終了
    end
    R->>R: 終了確認と回収
```
