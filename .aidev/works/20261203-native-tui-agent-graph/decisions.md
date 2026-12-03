# 決定記録

## D1: 通常TUIのローカルグラフを一連の利用単位として移行する

- 背景: native移行のT8.18.graph-tuiが残り、通常TUIには入口・画面が無い。TS固定HEADの実物にはgraph表示・ライブ窓・線フォーム・pane追加がある。
- 決定: full/autonomousの一つのworkで、利用者がグラフから設定と同run操作まで行える経路を扱う。上流はSol medium、実装/試験/独立点検はTerra medium、rootが一次照合・実行・CLI/state/commitを所有する。既存のユーザー包括許可を継続し、追加の方針判断が必要にならない限り止めない。
- 理由: 単なる公開型/キー/描画の微小workに分けず、同じ機能の層をtaskにまとめる。現行API・VTの部品を再利用する。
- 影響: researchで実行回数の正本と公開境界、線設定とpane追加の部分成功、ライブ窓の入力/解除所有を調べてからdesignへ進む。旧Node互換・新engine・他OS/新規遠隔graphは加算しない。
