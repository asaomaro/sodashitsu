# 決定記録

## D1: 凍結したA側sliceをproducer順で8タスクに分解する
- 背景: 兄弟02-bridgeは正式外部552outcomes/独立再review/strictを完了。親T3のA側catalog/SSH/current所有を実装する段階になった。
- 決定: native保存、SSH child、A link、realm binding、profile manager、操作job、実起動終了、恒久smokeの順で直列実装する。rootが実装と一次照合、重要T1..T7はtaskcheck、T8はcross/fresh final。
- 理由 / 代替案: 親の分割とscopeは確定済みであり再設計/再分割やユーザー確認を要しない。共有するauth/storage/current linkは直列のproducer順で結線する。
- 影響: T8のcommitted外部正式検証はtest工程で消化し、coding承認時は未チェックを許容する。04公開proxy/CLI/metadata購読、05Vue、親共同受入、上位残機能は継続して進める。この子の完了で全移行完了とはしない。
