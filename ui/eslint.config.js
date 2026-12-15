import js from '@eslint/js';
import globals from 'globals';
import svelte from 'eslint-plugin-svelte';
import tseslint from 'typescript-eslint';
import svelteParser from 'svelte-eslint-parser';

export default tseslint.config(
  {
    ignores: [
      'dist',
      'dist-tauri',
      'node_modules',
      'src/lib/api/generated',
      'playwright-report',
      'test-results',
    ],
  },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  ...svelte.configs['flat/recommended'],
  {
    languageOptions: { globals: { ...globals.browser, ...globals.node } },
    rules: {
      '@typescript-eslint/no-explicit-any': 'error',
      '@typescript-eslint/consistent-type-imports': 'error',
      '@typescript-eslint/no-unused-vars': [
        'error',
        { argsIgnorePattern: '^_', varsIgnorePattern: '^_' },
      ],
      // Reactive collections are intentional in stores; SvelteMap noise is not useful here.
      'svelte/prefer-svelte-reactivity': 'off',
      'svelte/no-navigation-without-resolve': 'off',
    },
  },
  {
    files: ['**/*.svelte', '**/*.svelte.ts'],
    languageOptions: { parser: svelteParser, parserOptions: { parser: tseslint.parser } },
  },
  {
    // Screens and shell reach the backend only through the typed client (CLAUDE.md rule 7).
    files: ['src/**/*.{ts,svelte}'],
    ignores: ['src/lib/api/**', 'src/**/*.test.ts', 'src/main.ts', 'src/test-setup.ts'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          patterns: [
            {
              group: ['**/api/mock', '**/api/mock/**', '**/mock/seed/**', '**/mock/handlers/**'],
              message: 'Import from lib/api/client or lib/api/types, never from lib/api/mock.',
            },
            {
              group: ['@tauri-apps/*'],
              message: 'Use the Transport interface, never invoke directly.',
            },
          ],
        },
      ],
    },
  },
);
