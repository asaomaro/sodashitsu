import {defineConfig} from '@playwright/test';
import base from './playwright.config';
export default defineConfig({...base,testMatch:['agent-observation-ui.spec.ts','agent-observation-integration.spec.ts','agent-observation-family.spec.ts']});
