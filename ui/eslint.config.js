import js from '@eslint/js';
import reactHooks from 'eslint-plugin-react-hooks';
import globals from 'globals';
import tseslint from 'typescript-eslint';

export default tseslint.config(
  {
    ignores: [
      'dist',
      'dist-fake',
      'coverage',
      'playwright-report',
      'test-results',
      'src/api/types.gen.ts',
    ],
  },
  js.configs.recommended,
  ...tseslint.configs.strict,
  {
    files: ['**/*.{ts,tsx}'],
    languageOptions: { globals: { ...globals.browser, ...globals.node } },
    plugins: { 'react-hooks': reactHooks },
    rules: {
      ...reactHooks.configs.recommended.rules,
      // Engineering section 11: no `any`, and no comment that switches the checker off
      '@typescript-eslint/no-explicit-any': 'error',
      '@typescript-eslint/ban-ts-comment': 'error',
      'no-restricted-syntax': [
        'error',
        {
          selector: "CallExpression[callee.property.name=/^(only|skip)$/][callee.object.name=/^(it|test|describe)$/]",
          message: 'Do not commit .only or .skip tests.',
        },
      ],
    },
  },
  {
    // the pretend client and its samples are for tests and pictures: one import from a screen puts all of
    // them into the real app's script (Step 10br, B-350); the app itself loads them only when asked to
    files: ['src/**/*.{ts,tsx}'],
    ignores: ['src/**/*.test.{ts,tsx}', 'src/test-utils.tsx', 'src/api/{fake,fixtures,openingSamples,cardPictures}.ts'],
    rules: {
      'no-restricted-imports': ['error', { patterns: [{ regex: '/(fake|fixtures|openingSamples|cardPictures)$', message: 'Samples are for tests: they would end up in the real app.' }] }],
    },
  },
);
