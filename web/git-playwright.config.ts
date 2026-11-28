import {defineConfig} from '@playwright/test';
export default defineConfig({testDir:'tests',testMatch:'git-ui.spec.ts',workers:1,reporter:'line',use:{headless:true}});
