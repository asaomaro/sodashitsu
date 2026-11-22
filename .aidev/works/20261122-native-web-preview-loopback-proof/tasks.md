# タスク · WebプレビューヘルパーのブラウザーPC確認

型とOriginを確定してから証明待受を実装し、実Chromiumの結果を観測する。プロトコルと権限を扱うT1・T2は個別独立点検、試験のT3は横断点検に含める。

- [x] T1 · locatorと証明の型を定義する。
      対象: `crates/protocol/src/web_preview/{offers.rs,probe.rs}` と親モジュール / 調査 R1、R2
      依存: なし
      AC: AC1, AC2
      既存のループバックOrigin判定を使い、公開locatorの三項目と入力証明の二項目を分ける。正規UUID、同じOriginと完全一致する `/probe` URL、パディング無しの正規Base64で32バイトになる値を受け入れる。余分なキー、非正規の末尾ビット、パディングを個別に拒否し、locatorの実JSONにsecretを出さない。既存表示のEndpointと同じauthority制約を維持する。
- [ ] T2 · IPv4ループバックの一時待受、消費、停止を実装する。
      対象: `crates/preview-helper/src/{probe.rs,probe/,gateway.rs,gateway/access.rs}` / 調査 R1、R2
      依存: T1
      AC: AC1, AC2, AC3
      接続・機器・表示・親Originを結び付け、既存の管理Origin判定・暗号乱数を使う。GETとHostを検査し、固定メッセージとCSPを生成する。接続16件の保持後の17件目、ヘッダー8192と8193バイト、接続から5秒と発行から30秒の等号を実ソケット・制御した時刻で調べる。正しい入力2件の並行消費では一件だけ成功する。最初の物理writeの直前または部分書込みの後を保留し、その間の失効後に旧本文の残りが流れず同じ待受と接続が終了することを確認する。拒否で証明を残し、消費・明示停止・所有Drop・期限でタスクと実接続が閉じる。
- [ ] T3 · 実Chromeと配布ヘルパーの起動確認を受け入れる。
      対象: `crates/preview-helper` の試験用入口、`scripts/smoke` とブラウザー用fixture、工程の受け入れ記録 / 調査 R3
      依存: T2
      AC: AC1, AC2, AC3
      実Chromeの管理Originと異なる別親のiframeを用意する。許可された親だけが同じwindow・Origin・IDの証明を得る。別親は実Chromiumのエラーと一致するメッセージ0件を観測する。試験用Rust入口から公開locatorだけを出し、ブラウザーから得た証明をRustの標準入力へ渡し、消費の成功と同じ入力の再消費拒否を真偽値で受け取る。照合入力は出力しない。外部worktreeの新しい `./scripts/smoke --preview-loopback-proof` でT2の物理回収試験、実ブラウザーの確認、既存 `--preview-helper-core` の実Chrome・実OpenSSHを起動する。
