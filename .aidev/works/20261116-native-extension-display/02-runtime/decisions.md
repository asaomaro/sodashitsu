# 決定記録

## D1: 親のruntime境界を継承し、正式確認はtest/reviewで消化する
- 背景: 01-coreの現在値/Model/weak link/guard/event producerは独立review済み。親の02境界はactual source/Broker/Preferences/HTTP-WSまでで、rendererは03が実体を提供する。
- 決定: T1〜T6を直列で実装・独立点検・各local commit、T7はtest/reviewで消化してcoding承認時は未チェックでよい。実service/保存/transportを結線し、存在しないassetや常時trueのgrantを作らない。
- 影響: 子の単独契約を実served frame/Vue/SDKの結合受入へ広げず、親へ穴を明示する。途中push/PRはせず、子review後も次のrendererへ自動前進する。
