# タスク · Linux端末版のX11画像貼り付け

T1〜T3は個別点検を掛ける。T4の実行証跡は全体の独立点検と最終レビューで確かめる。完了した作業をローカルでコミットする。

- [x] T1 · 現在の接続に束縛した画像アップロードを用意する。
      対象: `crates/tui/src/connection.rs`、画像返信の型と同じ形式の検証
      依存: なし
      AC: AC1, AC2, AC3
      認証済みWSの接続IDとrunを使って既存HTTPへ送信する。期限と返信の上限、絶対パス、返った形式の取り扱いを検証する。

- [x] T2 · X11クリップボードを有界に読む。
      対象: `crates/tui/src/clipboard.rs`、TUI crateの依存とモジュール
      依存: なし
      AC: AC1, AC2, AC3
      固定引数のxclipに最小の環境を渡す。形式順序、データ上限、SSH・Wayland回避、期限、終了による子プロセスの回収を確認する。

- [x] T3 · Ctrl+V、順番、画像タスクの範囲を端末入力につなぐ。
      対象: `crates/tui/src/{input,interactive,view}.rs`
      依存: T1, T2
      AC: AC1, AC2, AC3, AC-I1
      既存FIFO、端末の貼り付けモード、同じrunの生入力を再利用する。画像処理と同時に通常の描画、端末巡回、終了、権限失効の検出を機能させる。

- [x] T4 · 独立したX11と内外のPTYで受け入れを検証する。
      対象: `scripts/smoke_terminal_*`、`scripts/smoke`、`docs/tui.md`
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC-I1
      実ローカルX11と既存の認証済み画像受け口へ接続し、保存バイト、パスの入力順、フォールバック、サイズ上限、画像処理中の切替と終了を確認する。
