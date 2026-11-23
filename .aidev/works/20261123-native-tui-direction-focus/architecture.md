# 構造 · Linux端末版で隣のペインを選ぶ

```text
外側TTY → 通常TUIの方向キー → 現在のLayoutと見えている稼働run
        → 対象を求めて外側の選択を描画 → 私有HTTPでフォーカス保存
        → actorで現在の配置と全runを照合 → 入力を再開
```

## 責務

- デコーダーは修飾キーと貼り付けを分ける。通常TUIが方向の選択と入力の停止、画像処理の終了を扱う。
- 分割木の候補決定は、現在の選択UUID、方向、表示中の稼働ペインだけを入力に取る。別の保存・再配置は行わない。
- 既存の確定経路は対象の描画、run、私有フォーカスの保存を扱う。旧配置やrunへの要求で保存できない場合は入力を再開せず、外側端末を復元する。

## 依拠する既存の事実

- `crates/tui/src/navigation.rs::collect` と `crates/domain/src/model.rs::Layout` が分割の順と軸の情報を持つ。
- `crates/tui/src/view/tab.rs::finish_switch` は描画・ACK後に現在の選択する実行の証明を保存する。
- `crates/server/src/runtime/panes/hub.rs::edit_displayed_terminal_tab` はフォーカス保存時に認証・配置・全表示runを確かめる。

## 対応する受入基準

- AC1。方向、見えている稼働ペイン、保存された選択を結線する。
- AC2。選択中は入力を止め、古い配置やrunはサーバー側でも拒否する。
- AC3。無効な対象、固定表示、認証終了を既存の表示・復元境界で扱う。
