# 決定記録

## D1: 次の利用単位はSSH先の既存セル指定PNG表示とする

- 背景: ユーザーの全移行を止めず進める指示と、親T13.01の未完範囲、ローカルPNGの既存受入、直前Git workのdeliverに基づく。rootが現物のWeb側とB側の画像購読拒否を直接確認した。
- 決定: 既存形式・既存OpenSSH・Linux Webに絞り、画像を読む→履歴→同じ端末への入力という約4taskの一つのworkにする。状態・輸送・描画の所有を跨ぐためfull/autonomousを選ぶ。別画像基盤・移行互換・新SSHを作らない。
- 理由: ローカルのセルモデルとparser、既存muxとVue画像layerを接続すれば受入が閉じる。Kitty全体・遠隔TUI・他OSは別の利用単位として残す。
- 影響: state/metrics/承認/check更新・commitはroot、上流整理はSol medium、実装・検証・内部独立点検はTerra medium。rootは一次資料を直読する。利用者確認を追加せず既存の承認範囲内で進める。

## D2: 画像購読の既存optionと一時的な描画のcurrentを再利用する

- 決定: 通常のinline_images optinと任意graphicsを使い、Helloへ新しいcapabilityを足さない。画像が無いcommitを正常な文字表示として扱う現行契約であり、旧版推測の互換処理は導入しない。Bの正規TerminalClient/lease/pane/runとAのscope/mux境界を維持する。
- 描画は通常/仮/引継ぎのcurrentを伝播し、文字描画のawait後に最初の画像採用とDOM更新を同期で行う。採用後のrAFは受理済snapshotと現在のpaintedSnapshot/存続に限定する。一時handoverのcurrentを採用後の長期表示へ持ち込まず、背景画面のrAF待ちも新設しない。
- 文字適用開始前の失効では既受理readonly表示を保持できる。開始後失効は同じapplyが最新の場合だけ画像をclearし、新しいapplyの表示を古い処理から消さない。実装時に負対照と初期化・handover回帰で確認する。

## D3: 既存境界を維持し、architectureを重ねず3タスクへ進む

- 共通protocol4.5の4条件をrootで確認した。責務移動・新しい依存方向・共有部品抽出はなく、新規構造/パターンは作らない。内部のcurrent callbackを既存の描画境界へ渡す仕様はdesignで具体化済みで、複雑なwire/schema/保存状態を増やさない。tasksへ直接分解できるため任意architectureは省略する。
- 実装まとまりはbackend購読と既存mux検証、Web描画所有、配布実SSH利用と文書の3件とする。B/Aを試験だけで分割せず同じRust owner・固定release buildへまとめ、ユーザーの過剰分割を避ける指示に従う。

## D4: 新規画像オプトインの検証と実不具合の負対照を分ける

- tasks具体化で、Bの既存の意図した画像無効化を新しい機能範囲へ広げる点と、Webの描画所有の実不具合を修正する点を区別した。前者は同じ固定binaryでflag無し/falseとtrueの実Mux応答を比較し、単に旧flagを戻すためだけの全Rust再buildは行わない。後者と実装中に発見する製品不具合は規約通り修正前production条件で失敗・raw・復元cmp・正例を確認する。
- designの検証方法だけを明確化し、interface/挙動/受入条件は変更しない。設計の該当文を独立R2で点検し、task計画と一致させる。

## D5: Bプロセス停止は実SSHの配布検証で観測する

- rootは `runtime/http/agents/tests.rs::Fixture::finish(self)` がserver.shutdownと完了確認・隔離root削除までfixtureを消費することを直読した。T1は同じ生存リンク上のACK非応答/realm closeと別pane継続、permit回復を観測する。Bプロセス停止そのものは別の事象なのでT3の実SSH fixtureで停止/再起動と旧結果の失効を個別に確認する。
- 受入AC3は変更しない。T1がB停止やAのWS proxy全体まで単独で検証したとは記録せず、T3までの検証対応を明示する。B unit fixtureへ新しいshutdown制御基盤を作らない。
