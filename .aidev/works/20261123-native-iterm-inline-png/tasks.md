# タスク · ローカルWeb端末のiTerm2 PNG

- [x] T1: VTEからグリッドへの入力、PNG検証、画像片と資産の上限、既存セル操作との整合を実装する。独立点検対象。
      対象: `third_party/vte`、`third_party/alacritty_terminal`、端末入力試験 / [A1](research.md#a1--固定typescript版) [A2](research.md#a2--rust側が所有する端末と行順) [A4](research.md#a4--png検証とリソース)
      依存: なし
      AC: AC1, AC2, AC3, AC4
- [ ] T2: 画像付きスナップショットの行と資産を投影し、現行WS、Vueのモデルと文字端末クライアントで扱う。独立点検対象。
      対象: Rust端末投影、サーバーの購読、Vueプロトコル、TUI投影 / [A2](research.md#a2--rust側が所有する端末と行順) [A3](research.md#a3--ビューと既存クライアント)
      依存: T1
      AC: AC2, AC3, AC4
- [ ] T3: Vueの可視画像面と解放処理を実装し、ビルド済みWeb画面を実PTYとChromiumで検証する。画素、同じrun再購読、別runへの切替、部分上書き・消去、カーソル・選択、上限時の文字表示と入力を確認する。URLと対象の寿命を含むため独立点検対象。
      対象: `web/src/components/TerminalPane.vue` と補助、ブラウザー試験 / [A1](research.md#a1--固定typescript版) [A3](research.md#a3--ビューと既存クライアント)
      依存: T2
      AC: AC1, AC2, AC3, AC4
