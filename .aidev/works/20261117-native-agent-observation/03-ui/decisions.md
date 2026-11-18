# 実装方針

## D1: scopeと工程配分
- 親T3/01・02の実contractを継承し、UI/client/dialog/実DOMへ限定。実HTTP APIはあるがVueの利用者操作はこの子で初めて受入する。上位T7/T8全体/CLI-TUI/desktop/他OS/正式性能は完了にしない。
- T4の正式committed外部smokeはtest、fresh finalとtask完了checkはreviewへ配分し、coding承認時はT4未checkを許す。見た目/docs/tests-onlyはcrossへ、重要3taskは独立taskcheck。親の統合test/reviewは省かず、子review後自動前進して続行する。
