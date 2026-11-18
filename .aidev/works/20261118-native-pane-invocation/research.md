# 調査メモ — ペイン内 CLI の現在の起点

## 既存コードと機能

- Rust の各 PTY は `setsid` と `TIOCSCTTY` でセッションを持つ。セッションの先頭 PID と run UUID は既存の実プロセス所有オブジェクトと Hub の slot が保つ。実装は `crates/pty/src/linux/owned.rs` と `crates/server/src/runtime/panes/hub.rs`。
- 作成で PTY は状態公開の前に立ち上がり、保存に失敗すると join まで回収する。開始直後のフックや CLI を別のペインに割り当てず、公開済み状態に採用する順序を設計する。同じペインの start では新しい run UUID が作られる。
- Rust の bridge は `runtime/bridge/endpoint.rs` に Linux abstract listener、限定公開するレコード、状態ディレクトリの所有・差し替え検査と実回収を持つ。抽象名のアクセス制御を chmod に依存できない。ブリッジ通信用の一時認証をペインに流用しない。
- 元実装の `docs/sodactl.md` にあるペイン用受け口は自分のペインの ask/display を扱い、他ペイン操作やログイン発行は提供しない。Rust の現行形式では OS と実 run の根拠に結び付ける。元の自己申告フィールド・wire・認証の fallback は移植しない。

## 一次資料と最小確認

- Linux の Unix socket は接続した時点での PID、UID 等を `SO_PEERCRED` で返す。abstract 名にはファイルのモードによる制御がなく、全参照が閉じるとカーネルが回収する。[unix(7)](https://man7.org/linux/man-pages/man7/unix.7.html)
- `setsid` は新しいセッションの先頭になる。子はセッションを継承し、exec 後も同じ ID。サーバーは `getsid(peer_pid)` で問い合わせられる。[setsid(2)](https://man7.org/linux/man-pages/man2/setsid.2.html) [getsid(2)](https://man7.org/linux/man-pages/man2/getsid.2.html)
- 隔離した Unix socket と実 PTY で、子の子プロセスの kernel PID が先頭 PID と異なるまま同じ SID を持ち、同 UID でも別セッションから接続すると SID が一致しないことを確認した。結果は `explorations/peer-session.json`。本体の所有判定、起動直後、PID 再利用、受理後の切断はこの実験だけでは立証していない。

## 設計で確定する事項

- 既存の実所有 token や process identity を再利用して失効と PID の再利用を管理する。要求の pane UUID を出所判定の根拠にしない。ソケットの通知を他UID用のOS sandboxと扱わない。POSIX session を明示的に切り離したプログラムを扱う必要性は、現行フック/CLIの実際の起動を確認して判断する。
- パス長、server boot の世代、受理した接続を回収する順序、静止時の待受け、最大枠、絶対期限、許可した要求の最小データを確定する。スコープ確認と request 処理を同じ所有経路で行い、認証済みHTTPや別マシンへフォールバックしない。
- 追加の診断コマンドと、既に仕様がある `sodactl display --features` を最初の実経路とする案を比較する。表示の変更・質問フォーム・実フック・作業先の保存/操作は後続の別作業で接続する。

サーバーは既に Linux で Nix 0.31.3 の `process` 機能を使い、同バージョンに安全な `getsid` がある。起動済み PTY の `Handle::pid` と `Slot::run_id` を今の Hub が保持している。プロセスの主張を検索の手掛かりとして受ける案なら、ペインの申告IDとカーネルのセッションIDを独立に照合し、全プロセスの走査を避けられる。公開前の起動・早期終了・PID再利用の調停は追加の設計と実テストが必要。

隔離実験の再現コマンドは `python3 explorations/peer-session.py`。保存するソケットファイルがない abstract アドレスで同じ実験を行い、閉鎖後に接続できないことも確認した。環境は Linux 6.6 WSL2。元資料の機能調査は Node 版のファイルを読み取り、旧版の実行やデータ変換は行わなかった。


設計の独立点検で、接続時の数値PIDを後から引くと元のプロセスへ固定できない点を確認した。固定したカーネルプロセス参照を必須にすると対応するLinuxに制約が増える。そこで既存のLinux向けOS資格検証と、Rustの現在のPTY実行が発行する個別認証材を組み合わせる。実験はマシン上のセッション識別の事実として残し、製品が数値PIDを認証に採用したという記録にはしない。
