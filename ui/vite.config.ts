import {fileURLToPath} from 'node:url';
import {defineConfig} from 'vite';

export default defineConfig({
    resolve: {alias: {'@': fileURLToPath(new URL('.', import.meta.url))}},
    build: {
        lib: {
            entry: 'src/ExtraFields.tsx',
            name: '__tabularis_plugin__',
            formats: ['iife'],
            fileName: () => 'extra-fields.js',
        },
        rollupOptions: {
            external: ['react', 'react/jsx-runtime', '@tabularis/plugin-api'],
            output: {
                globals: {
                    react: 'React',
                    'react/jsx-runtime': 'ReactJSXRuntime',
                    '@tabularis/plugin-api': '__TABULARIS_API__',
                },
            },
        },
    },
});
