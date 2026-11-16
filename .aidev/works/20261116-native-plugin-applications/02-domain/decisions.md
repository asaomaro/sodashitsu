# 決定記録

## D1: 親で凍結したdomain producerを六実装taskと正式確認へ分解
- 決定: current型/Rust mechanical consumer→pure plans→actual通常保存→Hub terminal所有→Source coherent publication→Vue/CLI baselineの順に直列実装する。T1〜T6は状態/protocol/所有を触るため重要taskcheck、各local commit。T7はtest/reviewで消化しcoding/check件数へ含めない。
- 理由: domain wireの変更は全consumerへ及ぶ。旧shape救済を入れずcurrentを同時更新し、actor/API/SDK/完成UIは凍結した後続03/04/05へ渡す。通常保存/再起動を移行コードと混同しない。
- 影響: 子の単独契約・実Hub/保存/Sourceと既存baselineを検証し、親が全actor/API/SDK/Vueを結合受入する。途中push/PR無し。

## D2: app構成planはDeserializeの無いtyped AppEditへ分離
- 背景: 既存workspace_operationはdomain Editを直接HTTPからDeserializeする（research A2のcurrent HTTP consumerを確認）。新appの宣言/grant/revision確認は03が担当する。
- 決定: ordinary Editは現在の端末/構造操作だけに保ち、app/view/projectはAppEdit→plan_appの純粋typed入力にする。AppEditにDeserialize/HTTP入口を設けず、03の別admission経路だけが渡す。公開app mutationの認可をordinary endpointで迂回できない。
- 影響: 親のpure Edit責務を二つの型へ整理する実装詳細。新API/権限方針や凍結scopeは変更しない。追加探索0（A2内consumer確認）。
