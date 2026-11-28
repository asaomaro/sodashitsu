import { defineConfig } from '@playwright/test';
export default defineConfig({testDir:'tests',testMatch:'inline-paint.spec.ts',workers:1,reporter:'line',use:{baseURL:'http://127.0.0.1:4178',headless:true},webServer:{command:'pnpm exec vite --host 127.0.0.1 --port 4178 --strictPort',url:'http://127.0.0.1:4178',reuseExistingServer:false}});
