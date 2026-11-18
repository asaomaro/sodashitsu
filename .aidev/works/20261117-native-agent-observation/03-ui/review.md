# レビュー記録

## タスク点検ログ
- T1 R1: strict型/current HTTP transportの独立点検、`CHECK: ok / FINDINGS: 0`。T2 owner/T3 actual UIは未受入。
- T2 R1: current/actual promise/期限/失効ownerの独立点検、`CHECK: ok / FINDINGS: 0`。T3実UI結線は未受入。
- T3 R1: native dialog/App raw publication/current/focus/PTY境界の独立点検、`CHECK: ok / FINDINGS: 0`。正式外部smoke/cross/fresh finalはT4。
- cross R1: T1→T2→T3→T4の相関/current/実promise/期限/安全な表示/入力/focus/恒久smoke結線を独立点検、`CHECK: ok / FINDINGS: 0`。
