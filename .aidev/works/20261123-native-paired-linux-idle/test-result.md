# テスト結果 · 同条件でLinuxのSodashitsuのアイドル資源を比較する

## 直結で再採取した正式結果

2026-11-23 15:26:03–16:40:00 JSTに、双方のTUIと寸法保持の管理WSを、それぞれ同じ版の実サーバーへ直接つないだ。接続前後に両端のプロセス所有を `/proc` で照合した。1・9・32ペイン、実PTYのアイドルシェル、132列43行、履歴上限5000で揃えた。各試行60秒の待機後、1秒間隔で180点を採取した。両版とペイン数の6群を各3回、全18試行で確認した。

| ペイン | Node PSS中央値 | Rust PSS中央値 | PSS削減 | Node CPU | Rust CPU | 予算 |
|---:|---:|---:|---:|---:|---:|:---|
| 1 | 166.66 MiB | 26.12 MiB | 84.3% | 0.876% | 0.039% | 合格 |
| 9 | 149.46 MiB | 46.42 MiB | 68.9% | 1.394% | 0.035% | 合格 |
| 32 | 171.88 MiB | 102.53 MiB | 40.4% | 1.902% | 0.037% | 合格 |

サーバーとTUIの合計を採取した。CPUは論理CPU1個を100%とする時間加重値。18試行の3240点を採取ジャーナルと照合し、全6マニフェストが比較適格。PSSはすべてNodeの70%以下、CPUはすべてNodeの80%または0.5%の高い方以下。サーバー＋TUIのアイドル条件に対する受入。

WSL2 Linux 6.6.87.2、AMD Ryzen AI 9 HX 370、論理CPU20–23。Windows Balancedの電源設定を前後で照合した。固定採取コード `57ec24e1`。Node参照 `176b20258b2082fa92b70abebc07e08e3023caef`、Node.js 26.13.1、ビルド証跡SHA-256 `13efd7cbefe2fccf92e9ac4627cfafafe7441b4335ccb48a9b12c04846041e6f`。Rust `eed0a514e95c35c66b27b4f36be07ad8e4d88446`、rustc 1.100.0、配布実行物SHA-256 `a98b28b0d9e3d80ec66ef98692bda7cc9854a4f9e25faee9b58d7f76b24502ed`。 [直結の実経路と調査](../20261123-native-paired-linux-direct/research.md)

[直結の全生データ](evidence/formal-direct-idle-wsl2.json.gz) の展開後SHA-256は `ba59899a63785a255be4e8dd08d373731152f8e4da16ee35e46a57aef8d8f09f`。

## 初回に採取した条件の記録

後続の調査で、初回はRustの操作用TUIが検査用中継を通ると判明した。次の各節に初回の生値と補助WSの調査を保存する。親の予算判定は冒頭の直結試行を使う。

## 最初の正式試行で見つかった補助接続の期限

候補 `deae3eb5` は短縮試験の全6条件を通過した。しかし60秒待機と180サンプルを採取するRustの1ペイン試行では、採取後に寸法確認用WSが終了していた。Node版の1ペイン、Rust版の1・9ペインの生値を中断した実行の記録に保存した。これらの採取値は正式比較へ入れない。

```text
round 1, 1 pane(s), reference: sampled
round 1, 1 pane(s), candidate: restore: AssertionError
```

同じ外部固定バイナリと元の起動アダプターで、64秒を超えて補助WSを開いた後の再確認が失敗した。Rustサーバーの管理WSは受信が60秒無いと閉じる。

```text
Traceback (most recent call last):
  File "/tmp/soda-paired-idle.d4lC82sX/observe-owner.py", line 14, in <module>
    with observed_tab(binary, 1, settings, paired=True):
  File "/usr/lib/python3.12/contextlib.py", line 144, in __exit__
    next(self.gen)
  File "/tmp/soda-paired-idle.d4lC82sX/worktree/tools/perf/linux_tab_idle.py", line 88, in observed_tab
    assert setup.request(61, "ping")["result"] == {"pong": True}
           ^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/tmp/soda-paired-idle.d4lC82sX/worktree/scripts/native_ws.py", line 95, in request
    event=self.event()
          ^^^^^^^^^^^^
  File "/tmp/soda-paired-idle.d4lC82sX/worktree/scripts/native_ws.py", line 75, in event
    opcode,data=self.frame();assert opcode==1
                                    ^^^^^^^^^
AssertionError
```

両版の寸法確認用WSに同じ20秒間隔のWebSocket Pingを加えた。Rust側はPongを同じ接続から受け、採取後も補助WSの生存と端末寸法・runを照合する。採取用以外の既存の短時間校正ではこの設定を使わない。

## 固定修正版の外部確認

`80aec52b` の別作業ツリーで純粋試験33件、実PTYの短縮6試行、65秒待った補助WSの生存を確認し、aidev smoke 9コマンドを通過した。Rust配布バイナリは `eed0a514`、固定Node版は `176b20258b2082fa92b70abebc07e08e3023caef`。正式の再採取を2026-11-23 13:44:30 JSTに開始した。

## WSL2の正式アイドル比較

全18試行が完了し、各試行の60秒待機、1秒間隔の180サンプル、1・9・32ペインの両版各3試行を確認した。対象はサーバーと操作用TUIの2プロセスで、両版とも管理WSは表示用と寸法保持用の2本。各ペイン132列43行、履歴上限5000、新規の隔離状態。各版を交互に採り、同じ条件の3試行における540サンプルの合計PSS中央値と、時間加重したCPU率を比較した。

| ペイン数 | Node PSS (MiB) | Rust PSS (MiB) | PSS削減率 | Node CPU | Rust CPU | 予算 |
|---:|---:|---:|---:|---:|---:|:---|
| 1 | 133.38 | 26.17 | 80.4% | 1.031% | 0.043% | 合格 |
| 9 | 147.83 | 46.03 | 68.9% | 1.618% | 0.046% | 合格 |
| 32 | 167.84 | 102.69 | 38.8% | 2.157% | 0.046% | 合格 |

PSSの上限は同じペイン数のNode版の70%。アイドルCPUの上限はNode版の80%と0.5%の大きい方。CPU率は1論理コアを100%とする。全6マニフェストが正式記録の検査を通り、PSS・CPUとも3条件で予算内だった。

| 項目 | 値 |
|---|---|
| 採取時間 | 2026-11-23 13:44:30–14:58:06 JST |
| 実行環境 | WSL2 Linux 6.6.87.2-microsoft-standard-WSL2 x86_64、AMD Ryzen AI 9 HX 370、論理CPU 20–23 |
| 電源 | Windows Balanced `381b4222-f694-41f0-9685-ff5bb260df2e`。採取の前後で同じ |
| Node | ソース `176b20258b2082fa92b70abebc07e08e3023caef`、Node.js 26.13.1、ビルド証跡SHA-256 `13efd7cbefe2fccf92e9ac4627cfafafe7441b4335ccb48a9b12c04846041e6f` |
| Rust | ソース `eed0a514e95c35c66b27b4f36be07ad8e4d88446`、rustc 1.100.0、バイナリSHA-256 `a98b28b0d9e3d80ec66ef98692bda7cc9854a4f9e25faee9b58d7f76b24502ed` |
| 採取コード | 独立したdetached worktree `80aec52b` |

[正式試行の全生データと検査結果](evidence/formal-idle-wsl2.json.gz)の展開後SHA-256は `40ef0885b9a5a988caad9e0822524b3b8775b001ed838ac73275126f59f12882`。試行ごとの読み出し用ログは `/tmp/soda-paired-idle.d4lC82sX/formal-r2.json.trials.jsonl`。[中断した初回の生値](evidence/interrupted-first-run.jsonl.gz)も保管した。

測定対象は端末が待機している時点の基盤。端末出力負荷、打鍵・スナップショット・RPC・起動遅延、30分の連続負荷、拡張や音声・デスクトップを含む全体と、ほかのOSはそれぞれの結果で扱う。
