import {defineConfig} from '@playwright/test';
import base from './playwright.config';
export default defineConfig({...base,testMatch:['files-ui.spec.ts','files-integration.spec.ts','files-family.spec.ts']});
