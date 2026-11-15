# 点検・レビュー記録

## 上流の独立点検
requirements R1=0、design R1=0、architecture R1 should1（abort時lease所有の漏れ、D3で修正）/R2=0、tasks R1=0。件数は各doccheck記録に集約。

## タスク点検ログ
T1 R1: 指摘0件。実装差分のみの独立context。T1時点の未接続管理API warningはT2で結線するための一時状態。

T2 R1: 指摘0件。認証HTTPとbounded queue/再認証の差分を独立点検。

- [should][conv:-] `runtime/extensions.rs:259` cross R1: log取得でもsnapshot publishがdirty/reconcileを誘発し、read-only観測が登録置換と不要IO/Busyを起こす。対応: T3でLogのpublishを除外、実peer負対照を追加して再点検。

T3 R1: 指摘0件。D9/D10の製品修正、実peer/負対照、恒久smokeと文書を独立点検。cross R2と最終fresh reviewは継続中。
