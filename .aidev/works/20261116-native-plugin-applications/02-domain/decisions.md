# 決定記録

## D1: 親で凍結したdomain producerを六実装taskと正式確認へ分解
- 決定: current型/Rust mechanical consumer→pure plans→actual通常保存→Hub terminal所有→Source coherent publication→Vue/CLI baselineの順に直列実装する。T1〜T6は状態/protocol/所有を触るため重要taskcheck、各local commit。T7はtest/reviewで消化しcoding/check件数へ含めない。
- 理由: domain wireの変更は全consumerへ及ぶ。旧shape救済を入れずcurrentを同時更新し、actor/API/SDK/完成UIは凍結した後続03/04/05へ渡す。通常保存/再起動を移行コードと混同しない。
- 影響: 子の単独契約・実Hub/保存/Sourceと既存baselineを検証し、親が全actor/API/SDK/Vueを結合受入する。途中push/PR無し。
