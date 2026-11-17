import {defineConfig} from '@playwright/test';
import base from './playwright.config';
export default defineConfig({...base,testMatch:['work-inspection-ui.spec.ts','work-inspection-integration.spec.ts','work-inspection-family.spec.ts']});
