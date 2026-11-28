# 判断の記録 · 独立TUIの端末内画像

## D1 · 既存の画像を独立TUIでも読める利用単位で進める

- 背景　親T13.01には独立TUIでの画像表示が残る。主担当が固定TypeScriptの`packages/tui/src/image/{terminalImages,kittyOutput}.ts`を直読し、Rustの`projection::Commit`はgraphicsを無視し、tab接続の購読も画像を要求しないことを現物で確認した。Sixel画像のWeb/SSH/専用窓のworkはdeliver済み。
- 決定　独立TUIで、選択したローカル/SSHの端末の画像と文字を読み、履歴・配置変更と同run入力へ戻る流れを一つのfull/autonomous workに置く。画像受信、外側端末への描画と所有・後片付け、実環境の検証は同workのtaskにまとめる。
- 理由 / 代替案　形式や個別不具合ごとにworkを作ると一連の操作の受入が分散する。出力形式と実画面検証可能な範囲、上限、端末の検出と寸法はresearch/designで確定する。固定版は参考とし、再描画のquirkや古い形式の互換コードは持ち込まない。
- 影響　上流はSol medium、実装・テスト・内部点検はTerra medium。一次資料/固定実装の照合、承認・state/metrics、各taskのcommitはrootが担当する。利用者の既存の自律継続指示で進め、最後までpushせず履歴を保つ。正式資源比較や他OSの未検証を今回の受入で埋めない。charterは存在しない。

## D2 · 現在使えるTUI入口と未実装の導線を分ける

- 背景　要件作成前にrootとSolがRustの現物を確認し、現在のTUIにはSSH機器選択と端末本文のscrollback操作がないと分かった。`screen::viewport`は末尾を表示し、inputのScrollは質問などの画面に使う。Webの機器選択や固定TypeScriptのホイール操作をそのまま存在すると仮定できない。
- 決定　今回の独立受入は、Linuxの通常ローカル接続で単paneと選択tabの複数paneの画像・文字を読み、同runへ入力する流れとする。normal history/alternateの画像保持・セル整合、既存の切替・再購読・run所有は扱うが、SSH機器pickerや本文scrollbackの新しい操作UIはこのworkで追加しない。
- 理由 / 代替案　既存の入口に画像を接続する操作と、遠隔接続または履歴操作そのものを新設する操作は独立した受入単位である。現在ない操作を単なる画像試験として隠して追加すると範囲と証跡が食い違う。
- 影響　D1のlocal/SSHのうちSSH TUI操作と本文scrollback導線は全体移行の後続対象として親へ残す。今回から落として全機能完了扱いにはしない。外側の出力形式と実端末の検証可否はresearchで決める。
