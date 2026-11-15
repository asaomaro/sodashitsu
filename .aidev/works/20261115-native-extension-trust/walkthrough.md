# レビューガイド: native trust core

native登録全体・scope/rootを標準SHA256へ入れ、単一decisionで現在の承認を表すpure core。旧config/approval/Storeへ変換せず、次workの直接切替に使う恒久的module。

- fingerprint/instance_key: domain/scope/root byte長/UTF8/canonical登録値を明示。user rootなし/project絶対root必須。ファイル内容hashやIO信頼の判定ではない。
- private wire→Document::parse: strict現行version、同root/idの重複なし、数値u64 timestamp、approvedのnative Entry/id/hash整合、deniedの必須previous(nullable)を検査。自由入力を診断へ出さない。
- Document::plan: 入力identity/Entry scope/expectedhashと新record上限をclone前に検査。Approve/Denyは単一decisionへ置換、revoke2種は明示された範囲だけ変更、他recordの順を維持。512KiB出力まで確認して成功する。
- lookup: 現在decisionとの一致だけが権限。previousは比較資料。純粋lookupだけで状態は変えず、A承認のままBを観測してAへ戻すと既存A承認は有効。一方、明示decision置換後のpreviousは許可を復活させない。

11native試験はPython hashlibで独立に計算した固定SHA vector、全field変異、同digest拒否/時計逆行、両lookup履歴、容量時の元値保持、canonical膨張等を確認。Doc3compile-fail/static/cross/外部committed10入口成功。旧Store/controllerと全製品統合/他OS/正式性能は未完了、親T2を閉じず直接切替へ継続する。
