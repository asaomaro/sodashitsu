# 決定記録

## D1: パッケージの次に実表示サービスをfull/autonomousで進める
- 背景: c6efa7aで導入管理を受入したがnative親T7の業務service routingは未完了。製品PortsはNoServicesを使っており、表示が実際に使える状態が必要である。
- 決定: 拡張所有のpanel/band/各formatと現在権限/失効・必要Vueを次のworkとして扱う。新しい共有状態・公開API・UIを伴うためfull、依存はpackage-install、既存feature branchを継続する。charter/backlog出自はない。
- 理由/代替案: 無関係な全workspace/agent/desktop機能を一括で混ぜず、必要な基本表示を実server/SDK/browserまで結線する。CLI/pane.sock/TUI・高度配置・artifact/app/task/desktop routingは後続taskへ明示し、T7全体完了にはしない。
- 影響: 要件後はresearchとarchitectureを実施し、規模に応じて単層subtaskへ割る。利用者が自律継続/各task local commit/最後に履歴維持pushを承認済みなので再確認せず進める。元repo/固定参照/実環境を変更しない。

## D2: 同期scope publicationと弱いcontroller接点を作る
- 背景: research F5でHubの現在documentとHostのwatch経由Registryに非同期の窓がある。表示のqueued actionを現在pane範囲へ結ぶには単独のwith_paneだけでは足りない。
- 決定: Hubの保存後publicationでRegistryへ同期的に反映してから共有documentを公開する。Hostの別watchから同じscopeを遅れて再公開する経路は外す。controllerの弱いlinkを公開し、eventとscope publicationに使う。副作用にはRegistry→現在document read→display modelの順にguardを取る。
- 理由/代替案: polling短縮は窓を閉じず、Portsにstrong Controllerを置くとcycleになる。全display処理をPTY actorへ統合する案はIO/表示と端末操作を結合しすぎるため不採用。
- 影響: 既存Host単独試験も現在のsource ownerから明示publishする形へ更新し、旧watchをfallbackとして残さない。late scope publication、queued event、caller取消と実回収に負対照/実結合を置く。

## D3: 公開frameは固定の空page、本文は実画面から専用portへ渡す
- 背景: researchのopaque frame試作が通過。主画面CSPを作者script向けに緩めたり、本文を同originの公開HTMLへechoしたりする必要はない。
- 決定: static/script用の固定pageと個別CSP/sandboxを用意する。fragment合い札・source・初回load/readyで一度だけMessageChannelを渡し、以後はportを使う。staticはDOMPurifyとMarkedを隔離frame内で使う。公開registryでdompurify3.4.18（MPL-2.0 OR Apache-2.0）/marked18.2.0（MIT）のversion/licenseをrootがpnpm viewで確認した。
- 理由/代替案: srcdocへの作者scriptは主画面CSPの継承を伴い、主画面の許可緩和を要する。serverでMarkdown/DOMを毎回処理する案より、必要時だけ起動するframe rendererへ分ける。自作の旧sanitizer/quirkは写さない。
- 影響: 固定asset/専用header/ライセンスと実browserの攻撃・focus・navigation試験を追加する。opaque frameはOS sandboxや任意scriptのCPU/heap/全networkの封鎖を保証しない。

## D4: frame準備と配送境界を明示する
- 背景: design R1のmust2件はreport列挙とframe単位の登録不足。rootの追加照合ではprocess::try_send_lineが実読取ではなくtransport受付であることも確認した。
- 決定: subscriptionとprepared frameをid/versionで登録し、collapse/更新/解除で旧queueを破棄する。表示metadata/dataにも一つのACK windowを付ける。owned actionは同期guard closureで現在policy/versionとtransport受付を直列化し、既定は拒否する。
- 理由/影響: capable renderer数と実prepared recipientを混同せず、遅いbrowserへ無制限に送らない。transportへ既に受け付けたbytesは遡って消せないと定義する。親結合でphase/visibility/版/policy変更とqueued/activeの境界を検証する。単に固定trueを返すproviderは実装しない。

## D5: rateの寿命を面/viewから分離する
- 背景: rootが構造の詳細化で、close→setやsubscribeし直しでbucketをresetできる曖昧さを確認した。実host RUNS_MAXは32（controller/model.rs:14）で、featuresは実admit後のpumpから呼ばれる。
- 決定: owner32枠は実run寿命、action rateは実WS lease寿命へ結び、表示のcloseやview交換ではresetしない。designの既存有限集合という方針をこの寿命へ具体化する。
- 理由/影響: transient name/targetでkeyを増やさず、正常なrun/connectionの回収で全bucketを消す。仕様scopeは増やさず、producerとserverの境界試験へ含める。architecture R1後の追加規則としてR2で点検する。

## D6: tasksで固定frameと実Vueを分けた四つの子へ具体化する
- 背景: architectureの3子候補をfileへ落とすと、最後のrenderer/Vueがasset/依存/port/CSPとpane/client/dialogを含み大きい。server段階で存在しないframeへのincludeやplaceholder成功を作る必要もない。
- 決定: 01-core→02-runtime→03-renderer→04-uiとし、scopeは親tasksで凍結する。02は実serviceとtransport、03で実固定assetを初めて追加、04で実UIが消費する。
- 理由/影響: 相互契約が揃って初めて使える高結合featureなので一つの家族とし、単独workの完了を偽らない。親T5はtest/review/deliverで消化しcodingを作らない。全結合は親へ集約し、子は単独契約だけ受入する。各task local commit、途中push無しの既承認方針を維持する。

## D7: 全結合を受け入れlocal deliverして次サービスへ継続する
- 背景: 4子review済み、親の実Rust/Node/served Vueを含む全100browser成功。初回16入口成功後に2既存browser退行を検出し、正式差し戻し→04T10 a65dff3で修正、最終6入口成功を合わせ恒久22のcoverageを閉じた。親cross/fresh final R1も指摘0件。
- 決定: 表示familyだけを受入し、現在workへlocal commitする。main未着地の家族実装をbase c6efa7aから測定する事前実装workであり、事後記録モードではない。次はplugin app/instanceとsemantic operationの要件/調査へ継続する。
- 理由/影響: tracker none・backlog/charter出自無し、remote未設定。ユーザー既承認のtaskごとlocal commit/途中push・PR無し/最後に履歴維持push/確認不要なら停止しない指示を適用する。人間のPR reviewは未実施。T7全体/他OS/正式資源等を完了扱いしない。
