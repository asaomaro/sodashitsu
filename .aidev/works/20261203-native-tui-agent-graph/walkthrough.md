# レビューガイド：通常TUIの連携グラフ

## 変更概要・目的

Linux通常sodaからグラフを開き、現在の連携を見て設定し、既存runの窓を操作して通常画面へ戻る。Vue/CLIのcurrentモデル・VT投影・起動と保存の所有を再利用する。旧TSのwireや保存互換は実装しない。

## 重要ポイント

- `crates/tui/src/view/tab/graph.rs:514` はグラフ/フォームの単一親管理接続を所有。旧返信は接続層で回収し、現在pendingと一致する返信だけが画面activationを起こす。同ファイル11行のhelperと実Form回帰がD13の境界。
- `crates/tui/src/view/tab/graph/window.rs:124` は既存run一つへの子接続を持つ。確認・実描画・ACK後の現在epochにだけ入力を認め、閉鎖/切断時に購読と遅延clipboardを解放する。PTYの再作成や終了は行わない。
- `crates/server/src/runtime/operator_requests/graph.rs:853` はsession・nonce・操作IDによる追加受付。受付後は独立ジョブが作成/起動/監督設定を所有し、現在receiptから明示Continueする。結果不明を未適用として再送しない。
- `crates/server/src/runtime/storage.rs:1346` はwriter待ちの期限と実pool.start時のloginを検査し、受付後の保存/回収はmonitorが所有する。Callerのfuture取消と、すでに受理された効果を分ける。

## 処理フロー

```mermaid
flowchart LR
  Normal[通常端末] --> Graph[グラフ・親管理WS]
  Graph --> Form[設定・追加フォーム]
  Form --> Job[受付済み独立ジョブ]
  Job --> Receipt[段階結果・明示Continue]
  Receipt --> Form
  Graph --> Child[既存runの子WS]
  Child --> Paint[confirm・実描画・ACK]
  Paint --> Input[現在epochの入力]
  Input --> Graph
  Graph --> Normal
```

## 検証と制限

`test-result.md` のAC対応表と正式v3を参照。通常両入口、実PTYの入力先/同PID、画像・clipboard、改訂競合/unknown/旧返信、部分成功と同一paneでの継続、固定入口と実OpenSSHの境界を観測した。Vue6/CLI strictと900 distinct Rust成功を組み合わせる。既存preview診断失敗1とignored8はD9の範囲外として残る。Linux以外、性能、新しい遠隔グラフや公式vendor CLIの新動作は受入に含めない。
