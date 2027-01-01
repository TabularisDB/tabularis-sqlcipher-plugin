import {readdirSync, readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';
import * as React from 'react';
import * as ReactJSXRuntime from 'react/jsx-runtime';
import {API_VERSION, defineSlot, type TypedSlotProps} from '@tabularis/plugin-api';
import {act, cleanup, fireEvent, render, screen} from '@testing-library/react';
import {afterEach, describe, expect, it, vi} from 'vitest';
import en from '@/locales/en.json';
import itLocale from '@/locales/it.json';

const slot = 'connection-modal.extra_fields';
type Props = TypedSlotProps<typeof slot>;
const bundle = readFileSync('dist/extra-fields.js', 'utf8');
const stored = {hasStoredValue: true, dirty: false, value: ''};

// Exercise the release IIFE using only the globals supplied by the sandbox.
function loadPlugin(translations: Record<string, string> = {}) {
    const register = vi.fn(defineSlot);
    const usePluginTranslation = vi.fn(
        () => (key: string, options: {defaultValue: string}) =>
            translations[key] ?? options.defaultValue,
    );
    const Plugin = runInNewContext(bundle + '\n__tabularis_plugin__', {
        React,
        ReactJSXRuntime,
        __TABULARIS_API__: {defineSlot: register, usePluginTranslation},
    }) as React.ComponentType<Props>;
    return {Plugin, register, usePluginTranslation};
}

function context(overrides: Partial<Props['context']> = {}) {
    return {
        driver: 'sqlcipher',
        extra: {passphrase: 'never-use-this'},
        setExtraField: vi.fn(),
        credentialFieldsHidden: false,
        setCredentialFieldsHidden: vi.fn(),
        secretFields: {},
        setSecretField: vi.fn(),
        ...overrides,
    };
}

const input = () => screen.getByLabelText<HTMLInputElement>(en.label);
const clearButton = () => screen.getByRole('button', {name: en.clearLabel});

afterEach(cleanup);

describe('SQLCipher passphrase bundle', () => {
    it('declares the bundled component and the SDK runtime version in the plugin manifest', () => {
        const manifest = JSON.parse(readFileSync('../.tabularium', 'utf8'));
        expect(manifest.ui_extensions).toContainEqual(
            expect.objectContaining({
                slot,
                driver: 'sqlcipher',
                module: 'ui/dist/extra-fields.js',
                api_version: API_VERSION,
            }),
        );
    });

    it('registers the typed slot, scopes translations and ignores other drivers', () => {
        const {Plugin, register, usePluginTranslation} = loadPlugin(itLocale);
        const view = render(<Plugin pluginId="sqlcipher" context={context({driver: 'other'})} />);
        expect(register).toHaveBeenCalledWith(slot, Plugin);
        expect(view.container.childElementCount).toBe(0);
        view.rerender(<Plugin pluginId="sqlcipher" context={context()} />);
        expect(usePluginTranslation).toHaveBeenCalledWith('sqlcipher');
        expect(screen.getByLabelText(itLocale.label)).toBeInstanceOf(HTMLInputElement);
        expect(screen.getByRole('status').textContent).toBe(itLocale.hint);
    });

    it.each([{secretFields: undefined}, {setSecretField: undefined}])(
        'offers no plaintext fallback without both secret APIs (%o)',
        (missing) => {
            const {Plugin} = loadPlugin();
            const ctx = context(missing);
            const {container} = render(<Plugin pluginId="sqlcipher" context={ctx} />);
            expect(screen.getByRole('alert').textContent).toBe(en.unsupported);
            expect(container.querySelector('input, button')).toBeNull();
            expect(ctx.setExtraField).not.toHaveBeenCalled();
        },
    );

    it('masks new input and forwards the exact text only to the secret API', () => {
        const {Plugin} = loadPlugin();
        const ctx = context();
        const {container} = render(<Plugin pluginId="sqlcipher" context={ctx} />);
        const field = input();
        expect(field.type).toBe('password');
        expect(field.autocomplete).toBe('off');
        expect(field.required).toBe(true);
        expect(field.value).toBe('');
        expect(field.getAttribute('aria-describedby')).toBe(screen.getByRole('status').id);
        expect(screen.queryByRole('button')).toBeNull();
        const value = "  一'🗝️-private  ";
        fireEvent.change(field, {target: {value}});
        expect(ctx.setSecretField).toHaveBeenCalledExactlyOnceWith('passphrase', value);
        expect(ctx.setExtraField).not.toHaveBeenCalled();
        expect(field.value).toBe(value);
        expect(container.innerHTML).not.toContain('private');
        expect(container.innerHTML).not.toContain('never-use-this');
    });

    it('leaves a stored passphrase untouched until the user explicitly clears it', () => {
        const {Plugin} = loadPlugin();
        const ctx = context({secretFields: {passphrase: {...stored, value: 'ignore-when-clean'}}});
        render(<Plugin pluginId="sqlcipher" context={ctx} />);
        const field = input();
        field.focus();
        field.blur();
        expect(field.value).toBe('');
        expect(field.required).toBe(false);
        expect(screen.getByRole('status').textContent).toBe(en.stored);
        expect(ctx.setSecretField).not.toHaveBeenCalled();
        expect(clearButton().getAttribute('type')).toBe('button');
        fireEvent.click(clearButton());
        expect(ctx.setSecretField).toHaveBeenCalledExactlyOnceWith('passphrase', '');
        expect(ctx.setExtraField).not.toHaveBeenCalled();
        expect(screen.getByRole('status').textContent).toBe(en.clearing);
        expect(document.activeElement).toBe(field);
        expect(screen.queryByRole('button')).toBeNull();
    });

    it('replaces a stored value without losing keystrokes to delayed host snapshots', () => {
        const {Plugin} = loadPlugin();
        const ctx = context({secretFields: {passphrase: stored}});
        const view = render(<Plugin pluginId="sqlcipher" context={ctx} />);
        fireEvent.change(input(), {target: {value: 'a'}});
        fireEvent.change(input(), {target: {value: 'ab'}});
        const delayed = {passphrase: {...stored, dirty: true, value: 'a'}};
        view.rerender(<Plugin pluginId="sqlcipher" context={{...ctx, secretFields: delayed}} />);
        expect(input().value).toBe('ab');
        expect(screen.getByRole('status').textContent).toBe(en.replacing);
        expect(ctx.setSecretField).toHaveBeenLastCalledWith('passphrase', 'ab');
        fireEvent.click(clearButton());
        expect(ctx.setSecretField).toHaveBeenLastCalledWith('passphrase', '');
        expect(input().value).toBe('');
        expect(ctx.setExtraField).not.toHaveBeenCalled();
    });

    it.each([
        ['draft', en.replacing],
        ['', en.clearing],
    ])('restores the pending edit "%s" on remount without sending it again', (value, hint) => {
        const {Plugin} = loadPlugin();
        const ctx = context({secretFields: {passphrase: {...stored, dirty: true, value}}});
        render(<Plugin pluginId="sqlcipher" context={ctx} />);
        expect(input().value).toBe(value);
        expect(input().hasAttribute('value')).toBe(false);
        expect(screen.getByRole('status').textContent).toBe(hint);
        expect(ctx.setSecretField).not.toHaveBeenCalled();
    });

    it('reports a rejected sandbox call without exposing the error or the passphrase', async () => {
        const {Plugin} = loadPlugin();
        const setSecretField = vi.fn().mockRejectedValueOnce(new Error('private-detail'));
        const ctx = context({setSecretField});
        const {container} = render(<Plugin pluginId="sqlcipher" context={ctx} />);
        fireEvent.change(input(), {target: {value: 'private-value'}});
        expect((await screen.findByRole('alert')).textContent).toBe(en.failed);
        expect(container.innerHTML).not.toContain('private');
        expect(ctx.setExtraField).not.toHaveBeenCalled();
        fireEvent.change(input(), {target: {value: 'next'}});
        expect(screen.queryByRole('alert')).toBeNull();
    });

    it('allows retrying a failed clear even on a new connection', async () => {
        const setSecretField = vi
            .fn()
            .mockResolvedValueOnce(undefined)
            .mockRejectedValueOnce(new Error());
        const {Plugin} = loadPlugin();
        render(<Plugin pluginId="sqlcipher" context={context({setSecretField})} />);
        fireEvent.change(input(), {target: {value: 'draft'}});
        fireEvent.click(clearButton());
        expect((await screen.findByRole('alert')).textContent).toBe(en.failed);
        fireEvent.click(clearButton());
        expect(setSecretField).toHaveBeenNthCalledWith(3, 'passphrase', '');
        expect(screen.queryByRole('alert')).toBeNull();
    });

    it('ignores a failed older request after a newer edit', async () => {
        const {Plugin} = loadPlugin();
        let reject!: () => void;
        const earlier = new Promise<void>((_, fail) => {
            reject = fail;
        });
        const ctx = context({setSecretField: vi.fn().mockReturnValueOnce(earlier)});
        render(<Plugin pluginId="sqlcipher" context={ctx} />);
        fireEvent.change(input(), {target: {value: 'a'}});
        fireEvent.change(input(), {target: {value: 'ab'}});
        await act(async () => reject());
        expect(screen.queryByRole('alert')).toBeNull();
        expect(input().value).toBe('ab');
    });
});

describe('translations', () => {
    it.each(readdirSync('locales').filter((file) => file.endsWith('.json')))(
        '%s covers each message',
        (file) => {
            const messages = JSON.parse(readFileSync('locales/' + file, 'utf8')) as Record<
                string,
                string
            >;
            expect(Object.keys(messages).sort()).toEqual(Object.keys(en).sort());
            for (const text of Object.values(messages)) expect(text.trim()).not.toBe('');
        },
    );
});
