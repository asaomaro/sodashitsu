# 決定記録

## D1: 同一tab内の配置調整をfull/autonomousの利用フローにまとめる

- 背景: 個別pane改名・終了をmainへ統合済み（bbf449d2）。残る個別pane配置を、細かなAPIや画面部品ごとのworkに分けず、利用者が配置を調整して同runへ戻る単位で進める。
- 決定: 同tabの入替え・境界比率調整・既存paneの辺への移動・確認付き置換を一つのworkとする。状態・保存・プロトコルと入力権限が関わるためfullを選び、利用者の継続指示に従いautonomousで進める。別tab/workspaceへの移動は独立した次の利用フローに残す。
- 理由 / 代替案: 基礎データ・更新証明・表示復帰を共有する操作をまとめ、同じ結合試験を小さなworkごとに繰り返さない。実装/試験はwork内のtaskで分ける。
- 影響: 上流はSol medium、実装・試験・独立点検はTerra medium。rootが一次source/依存照合、検証、記録とGitを所有する。T9.02.pane-management 1/36は全残範囲が受け入れられるまで加算しない。

## D2: 元実装の構造操作を直読し、既存domain経路へ移す

- 背景: rootが固定TSのSessionModel/SessionService/TuiDispatcher/pane RPC/LayoutTreeと現RustのEditを直読した。比率変更はRustに既存だがswap/edge move/replaceのEditはまだ無い。
- 決定: 形の変更はTSの既存木操作とfocusの順序を出発点にし、PTYの生成・回収・保存は現Rust domain/actorを使う。旧版救済や互換処理は持ち込まない。具体キー/対象選択/zoom中の扱いとapp/view保護はresearchで現物を確認して仕様化する。
- 理由 / 代替案: 要件だけから別の木操作を発明しない。同じUUID/run/PIDを保つことを、実状態と実PTYで検証する。
- 影響: TSの方向resizeは直近親split・同軸限定・a側比率への増減・0.05〜0.95clamp、置換はswap→target除去・zoom解除・sourceへのfocusという根拠をresearchへ継承する。別tab移動にはworktree制約と親削除があるため次の独立フローで扱う。
