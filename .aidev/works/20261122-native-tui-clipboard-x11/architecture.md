# 構造設計 · Linux端末版のX11画像貼り付け

```mermaid
flowchart LR
    tty[外側TTY] --> keys[既存入力デコーダー]
    keys --> order[上限付き入力FIFO]
    order --> view[現在のViewer]
    view --> clipboard[X11の読取り]
    view --> upload[現在のHTTP画像保存]
    upload --> view
    view --> ws[既存のペインrunの管理WS]
    ws --> ttyin[内側PTY]
```

- デコーダーは外側TTYから直接受けたCtrl+Vだけを画像入力として伝える。パース済みのブラケットペースト本文は引き続きテキスト貼り付けに渡す。
- FIFOの各項目は生バイトまたは1回の画像操作を表す。画像操作は最大のパスとペースト境界の容量を予約する。画像の取得と保存、通常入力の送信は同じFIFOの順序で処理する。
- Viewerは同時に一つの画像タスクだけを所有する。他の選択枝でWSの描画とローカル操作を処理し、選択の終了時にタスクを破棄する。X11の子プロセスとHTTPの駆動はそのタスクの所有に置く。
- X11モジュールはクリップボードの形式とバイトを読み、ネットワークや認証を扱わない。HTTPクライアントは接続ID、ペインとrun、通常セッションで画像を既存APIへ渡す。返すのは検証済みのパスか型付き結果。
- Viewerは現在の入力モードでパスを貼り付けに変換し、画像がない場合はCtrl+Vをその位置で送る。切替や終了が先に起きた場合は画像と保留入力を破棄する。入力は既存の描画済みrunへの送信を経由する。

```mermaid
sequenceDiagram
    participant U as 利用者
    participant V as 現在のViewer
    participant X as X11
    participant H as 現在の画像HTTP
    participant W as 現在のペインrunのWS
    U->>V: Ctrl+V、後続キー
    V->>X: TARGETSと選んだ画像形式
    X-->>V: 画像または選択なし
    alt 画像がある
        V->>H: 同じセッション、接続ID、ペイン、runで保存
        H-->>V: 検証対象のパス
        V->>W: 現在のペーストモードでパス
    else 選択なし
        V->>W: Ctrl+V
    end
    V->>W: その後の通常キー
```

## 作業の分け方

保存経路とX11の読取りは境界ごとに検証できる。結線のタスクで処理順とフォーカスを確かめ、外部固定候補では実X11と内外の実PTY、HTTPと管理WSを一度に観測する。

X11の取得側は期限や取消を受けた時点で子プロセスを終了して回収する。Viewerは選択の終了時に画像タスクへ取消を送って完了まで待ってから、次の接続を開くか端末を復元する。
