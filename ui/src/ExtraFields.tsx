import {useId, useLayoutEffect, useRef, useState} from 'react';
import {defineSlot, usePluginTranslation, type PluginSecretFieldState} from '@tabularis/plugin-api';
import en from '@/locales/en.json';

type Translate = (key: keyof typeof en) => string;

interface PassphraseFieldProps {
    field?: PluginSecretFieldState;
    setSecretField: (key: string, value: string) => void;
    t: Translate;
}

function PassphraseField({field, setSecretField, t}: PassphraseFieldProps) {
    const id = useId();
    const input = useRef<HTMLInputElement>(null);
    const revision = useRef(0);
    const [edit, setEdit] = useState<'replacing' | 'clearing'>();
    const [failed, setFailed] = useState(false);

    // Restore only this modal's pending value, without putting it in an HTML
    // attribute. Once typing starts, delayed iframe replies must not rewind it.
    const pending = field?.dirty ? field.value : '';
    useLayoutEffect(() => {
        if (input.current && !edit) input.current.value = pending;
    }, [edit, pending]);

    async function update(value: string) {
        const current = ++revision.current;
        setEdit(value ? 'replacing' : 'clearing');
        setFailed(false);
        try {
            // The sandbox bridge can return a promise despite the SDK's void signature.
            await setSecretField('passphrase', value);
        } catch {
            if (current === revision.current) setFailed(true);
        }
    }

    const status = edit ?? (field?.dirty ? (pending ? 'replacing' : 'clearing') : 'stored');
    const canClear =
        failed || status === 'replacing' || (status === 'stored' && field?.hasStoredValue);
    const hint = field?.hasStoredValue ? status : 'hint';

    return (
        <div dir="auto" className="flex flex-col gap-1 px-1">
            <label
                htmlFor={id}
                className="text-[10px] uppercase font-semibold tracking-wider text-muted"
            >
                {t('label')}
            </label>
            <div className="flex gap-2">
                <input
                    ref={input}
                    id={id}
                    type="password"
                    autoComplete="off"
                    autoCorrect="off"
                    autoCapitalize="off"
                    spellCheck={false}
                    required={!field?.hasStoredValue}
                    aria-describedby={id + '-hint'}
                    aria-invalid={failed}
                    onChange={(event) => void update(event.currentTarget.value)}
                    className="min-w-0 flex-1 px-3 py-2 bg-base border border-strong rounded-md text-sm text-primary focus:border-focus focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus pointer-coarse:min-h-touch"
                />
                {canClear && (
                    <button
                        type="button"
                        aria-label={t('clearLabel')}
                        onClick={() => {
                            if (!input.current) return;
                            input.current.value = '';
                            input.current.focus();
                            void update('');
                        }}
                        className="px-3 py-2 bg-base hover:bg-surface-secondary border border-strong rounded-md text-sm text-secondary hover:text-primary focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus pointer-coarse:min-h-touch"
                    >
                        {t('clear')}
                    </button>
                )}
            </div>
            <p
                id={id + '-hint'}
                role={failed ? 'alert' : 'status'}
                className={failed ? 'text-xs text-accent-error' : 'text-xs text-secondary'}
            >
                {t(failed ? 'failed' : hint)}
            </p>
        </div>
    );
}

const ExtraFields = defineSlot(
    'connection-modal.extra_fields',
    function SQLCipherFields({context, pluginId}) {
        const translate = usePluginTranslation(pluginId);
        const t: Translate = (key) => translate(key, {defaultValue: en[key]});
        if (context.driver !== pluginId) return null;

        const {secretFields, setSecretField} = context;
        if (!secretFields || typeof setSecretField !== 'function') {
            return (
                <p dir="auto" role="alert" className="text-xs text-accent-error">
                    {t('unsupported')}
                </p>
            );
        }

        return (
            <PassphraseField
                field={secretFields.passphrase}
                setSecretField={setSecretField}
                t={t}
            />
        );
    },
).component;

export default ExtraFields;
