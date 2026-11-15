# レビューガイド

対象差分はde8a6d0から本work最終HEAD。恒久的registration/trust coreは先行workで実装済みで、本workはIO/Controller/launchと全producer/consumerの直接切替。

最初にstore/configのdecodeとstore/approvalのSnapshot→writeを読む。単一current schema、不正既存記録の拒否、missing初期化、入力検証→writer/共通pool→lease→最新disk再read→native plan→有界encode→commit/settlementを確認する。共通persistとaccepted trackerの所有境界は維持した。

次にreconcile::Desired/Files::recheckとruntime::Registered/prepare、起動直前再checkを読む。scope/root/all-field fingerprintとdisabled/承認、blocking準備中の変更、同じfenceのspawn/登録、外部Denyの実子失効が対象。actionsのscreen/stale UI guardは維持し、timestamp文字列変換をu64へ変更した。

rootはno-includes/64KiBのgix parserとstrict UTF8 gitfileを使い、path spaceを保持する。新規依存52 lock package、既存version差替なし。rootの一次資料照合はresearchへ記録済み、旧Node oracle equalityを受入にしない。

tests/examplesはnative schemaの直接producerへ更新。107 tests、Deny強化runtime18、doc3、clippy/compiler/fmt、corrupt拒否だけを戻す負対照101/完全復元/Store7正対照、production3入口とcommitted外部13入口を根拠とする。

旧moduleのexport/feature/implicit shell経路は解除したが、unused config/approval/raw_json source/旧fixture/toolは次cleanupへ分離。端末quirk・実server/Vue/services/TUI/desktop/他OS/正式性能は親未完了。全製品の完了とは扱わない。
