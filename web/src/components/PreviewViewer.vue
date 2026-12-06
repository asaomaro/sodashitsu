<script setup lang="ts">
import { usePreviewOwner, type PreviewOwnerProps } from './usePreviewOwner';
const props = defineProps<PreviewOwnerProps>();
const emit = defineEmits<{close:[]}>();
const {viewer,busy,feedback,helperFailure,helperStarting,permissionAction,apps,name,port,opening,displays,
  selectedDisplay,mountedViews,permission,previewPanel,permitWaiting,manualOptions,grant,revoke,retryHelper,
  manualHelper,checkManualHelper,registerApp,openApp,loadApps,failure,closeApp,closeDisplay,bindFrame,appLoaded}=usePreviewOwner(props);
</script>

<template>
  <section ref="previewPanel" class="preview-view" tabindex="-1" aria-label="Webプレビューの表示許可"
    @keydown.stop @keyup.stop @copy.stop @cut.stop @paste.stop @wheel.stop>
    <div class="terminal-toolbar">
      <div class="terminal-heading">
        <strong>Webプレビュー</strong>
        <small v-if="viewer" role="status">許可済み <code data-preview-viewer-id>{{ viewer.id }}</code> · {{ viewer.helperConnected ? 'ヘルパー接続中' : helperStarting ? 'ヘルパーを自動起動しています…' : 'ヘルパー未接続' }}</small>
        <small v-if="feedback" role="status">{{ feedback }}</small>
        <small v-if="helperFailure" data-preview-helper-failure role="status">{{ helperFailure }}</small>
      </div>
      <button v-if="permission" ref="permissionAction" @click="revoke">許可を取り消す</button>
      <button v-else ref="permissionAction" :disabled="permitWaiting" @click="grant()">このペインでの表示を許可</button>
      <button v-if="helperFailure && !viewer?.helperConnected && !permission?.manual"
        class="quiet" :disabled="permitWaiting || helperStarting" @click="retryHelper">ヘルパーの自動起動を再試行</button>
      <button v-if="!permission?.manual && !viewer?.helperConnected"
        class="quiet" :disabled="permitWaiting || helperStarting" @click="manualHelper">表示を許可して手動で接続</button>
      <button v-if="permission?.manual && viewer?.helperConnected" type="button" class="quiet"
        @click="checkManualHelper">接続を確認</button>
      <button class="quiet" @click="emit('close')">閉じる</button>
    </div>
    <div v-if="manualOptions && !viewer?.helperConnected" class="preview-manual">
      <p>このブラウザーを使うPCのsodactlで、現在のURLにログインしてから実行してください。</p>
      <code data-preview-helper-login>{{ manualOptions.login }}</code>
      <code data-preview-helper-command>{{ manualOptions.helper }}</code>
      <button type="button" class="quiet" @click="checkManualHelper">接続を確認</button>
    </div>
    <template v-if="viewer">
      <form class="preview-register" @submit.prevent="registerApp()">
        <label>アプリ名 <input v-model="name" maxlength="80" required></label>
        <label>ポート <input v-model.number="port" type="number" min="1" max="65535" step="1" required></label>
        <button type="submit" :disabled="busy">アプリを登録</button>
        <button type="button" class="quiet" :disabled="busy" @click="loadApps(viewer.id).catch(error => feedback = failure(error))">一覧を更新</button>
      </form>
      <ul v-if="apps.length" class="preview-apps" aria-label="登録済みアプリ">
        <li v-for="app in apps" :key="app.id">
          <span>{{ app.name }} · {{ app.port }}</span>
          <button v-if="app.state === 'registered'" :disabled="!viewer.helperConnected || !!opening || busy" @click="openApp(app)">開く</button>
          <span v-else>停止済み</span>
        </li>
      </ul>
      <div v-if="opening" class="preview-toolbar">
        <span role="status">プレビューを開いています…</span>
        <button class="quiet" @click="closeApp">開くのを取り消す</button>
      </div>
      <div v-if="displays.size" class="preview-toolbar">
        <span role="status">プレビュー表示中</span>
        <label v-if="displays.size > 1">表示するアプリ
          <select v-model="selectedDisplay">
            <option v-for="[request, item] in displays" :key="request" :value="request">{{ item.name }} · {{ request.slice(0, 8) }}</option>
          </select>
        </label>
        <button class="quiet" @click="closeDisplay">プレビューを閉じる</button>
      </div>
      <iframe v-for="item in mountedViews" :key="item.request" :ref="node => bindFrame(item, node)"
        v-show="item.stage === 'active' && selectedDisplay === item.request"
        class="preview-frame" title="Webプレビューアプリ" sandbox="allow-scripts allow-same-origin allow-forms allow-downloads"
        referrerpolicy="no-referrer" :allow="`local-network-access ${item.origin}; local-network ${item.origin}; loopback-network ${item.origin}`"
        @load="event => appLoaded(item, event)" />
    </template>
  </section>
</template>
