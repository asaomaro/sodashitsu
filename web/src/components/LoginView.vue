<script setup lang="ts">
import { ref,onMounted } from 'vue';
const props=defineProps<{busy:boolean;error:string}>();const emit=defineEmits<{login:[string]}>();
const token=ref(''),input=ref<HTMLInputElement>();onMounted(()=>input.value?.focus());
function submit(){if(props.busy||!token.value)return;const value=token.value;token.value='';emit('login',value);}
</script>
<template>
  <main class="login"><form @submit.prevent="submit"><p class="eyebrow">SODASHITSU</p><h1>操舵室にログイン</h1><p>起動時に発行されたトークンを入力してください。</p>
    <label for="token">ログイントークン</label><input id="token" ref="input" v-model="token" type="password" autocomplete="off" spellcheck="false" required :disabled="busy">
    <p v-if="error" role="alert" class="error">{{error}}</p><button type="submit" :disabled="busy||!token">{{busy?'接続中…':'ログイン'}}</button>
  </form></main>
</template>
