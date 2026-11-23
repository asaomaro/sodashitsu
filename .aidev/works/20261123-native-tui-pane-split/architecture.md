# 構造 · Linux端末版でペインを右・下へ分割する

```text
通常のTUI → 右/下の分割キー → 表示中の選択とrunの証明
           → 私有Unix HTTP → actorの表示照合 → 通常のSplitPane
           → 新しい配置・選択runの証明 → 同じタブを確認
           → 全枠のTTY描画とACK → 新しいrunへ通常入力
```

## 境界と所有

- デコーダーはキーの修飾と貼り付けの境界を持つ。通常のタブ表示は選択と入出力、私有通信、終了を扱う。
- 私有ルーターは現在の管理WSが持つセッションを照合する。ペインactorは見えていた実行と最新状態を照合し、プロジェクトと元ペインから起動先を決める。新しいPTYの起動、保存、公開の所有は通常の編集へ渡す。
- 成功後は同じサーバーで、新しいレイアウトと選択runを確認する。元々見えていたrunも同じ条件で照合する。安全な表示を準備できない場合は外側端末を復元する。

## 依拠する既存の事実

- `crates/domain/src/operations.rs::Edit::SplitPane` は元の分割を保ち、右または下へ新しい分割を作り、新しいペインをフォーカスする。
- `crates/server/src/runtime/panes/topology.rs::apply_change_inner` は新しいPTYを起動し、保存済みの変更を公開する。公開できない場合は起動した新規PTYを回収する。
- `crates/server/src/runtime/panes/hub.rs::edit_displayed_terminal_tab` は私有ルートで使う表示の資格を照合し、`crates/tui/src/view/tab.rs::display_tab` と `finish_switch` は描画とACK完了を待つ。

## 対応する受入基準

- AC1。方向、既存cwd、選択runを結線し、新しいPTYを通常編集で所有する。
- AC2。サーバーの表示照合と確定後のTUI検証の両方を通り、入力は新しい描画とACKの後だけ再開する。
- AC3。固定表示では操作を無効にし、初回の失敗・接続終了・結果の不確定は外側の端末へ返す。
