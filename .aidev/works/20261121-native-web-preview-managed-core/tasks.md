# タスク · 手動・自動で共有するRustプレビューヘルパー

T1は認証済みの入出力を受け取る共通WS、T2は既存手動ヘルパーと共有入口、T3は外部のRustからの利用と配布確認。プロトコルと接続の所有を変えるT1、T2は個別点検し、T3は横断点検で確認する。

- [x] T1 · 管理WebSocketのフレーム処理を共有する。
      対象: `crates/management-client`、`crates/sodactl/src/ws_client{.rs,/}`、workspace定義とlockfile / 調査 R2
      依存: なし
      AC: AC3, AC4
      現行のwelcome・応答相関、上限、期限検査、錯綜した結果の扱いを任意のupgrade済み入出力で使えるようにする。CLIの実HTTP upgradeとCookie・Originを維持し、既存試験の通常WSと機器経路が返す最初のwelcomeの形を確認し、誤UUIDと期限の等号では対象RPCの物理送出0件を確認する。実ソケットで正しいID・相関不正・確定拒否・送信後の切断を与え、未送信と結果不明を区別する。通常の会話操作のメソッドと大小の応答制限を維持する。
- [x] T2 · 既存gatewayとセッションを共有入口へ移す。
      対象: `crates/preview-helper`、`crates/sodactl/src/web_preview/{gateway*,helper*}`、workspace定義とlockfile / 調査 R1・R2
      依存: T1
      AC: AC1, AC2, AC3
      閉じたプレビュー操作で共有Socketまたは代替の管理役を受け取る。割当てから接続・停止の寿命まで同じRust処理を担当させる。CLIの認証と既存引数、信号・準備JSON・実機械選択を維持する。既存gatewayの認可・上限、WS相関、Activeの閉鎖と期限の独立試験を移し、上流操作と範囲が変わらないことを確認する。既存のControlを実WSで試し、上流書込みを送信してから応答が失われる場合は受信転送が1件であること、確定した容量拒否の待ち直しでは全受信が最大2件であることを確認する。
- [x] T3 · 共有利用と配布CLIを受け入れる。
      対象: 共有クレートの独立呼出し試験、`scripts/smoke`、受入記録 / 調査 R2
      依存: T2
      AC: AC1, AC2, AC3, AC4
      交換可能な管理役を `Rpc` として渡し、実TCPの上流アプリとブラウザー役を使う。不一致UUIDと割当て待機中の停止では準備通知・待受が生じず、割当て後の呼出し元停止と管理経路切断では各接続が閉じる。それぞれを別々に試す。管理側の実WSはT1・T2に含める。保持中の上流EOF・ループバック待受終了と `run` の終了を観測する。`./scripts/smoke --preview-helper-core` から共有クレート・CLIと既存Chromium・OpenSSHを起動する。
- [x] T4 · 暫定・閉鎖中のゲートウェイをセッション終了まで所有する。
      対象: `crates/preview-helper/src/{session.rs,gateway.rs,gateway/tests.rs,gateway_tests.rs}` / 最終レビューR1
      依存: T2, T3
      AC: AC2, AC3, AC4
      Readyを保留した実待受で、停止が始まった後に待受終了まで `run` が待つことを確認する。Activeで閉鎖中の処理を破棄した場合も終了待ちを引き継ぐ。対象の修正を外した試験を流してから、復元した実装で合格を確認する。
