<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Button from './Button.svelte';
  import { t } from '../state/app.svelte';
  import { closeOnBack } from '../state/back';

  interface Props {
    open: boolean;
    title: string;
    confirmLabel?: string;
    danger?: boolean;
    busy?: boolean;
    onconfirm?: () => void;
    oncancel: () => void;
    /** An optional middle action, between Cancel and the main one. */
    secondaryLabel?: string;
    onsecondary?: () => void;
    children?: Snippet;
    /** Width in pixels. */
    width?: number;
  }

  let {
    open,
    title,
    confirmLabel,
    danger = false,
    busy = false,
    onconfirm,
    oncancel,
    secondaryLabel,
    onsecondary,
    children,
    width = 440,
  }: Props = $props();

  const FOCUSABLE =
    'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

  let dialog = $state<HTMLDivElement>();

  $effect(() => {
    if (!open) return;
    const prev = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    dialog?.querySelector<HTMLElement>('button.primary, button.danger, button')?.focus();
    return () => {
      if (prev?.isConnected) prev.focus();
    };
  });

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      oncancel();
      return;
    }
    if (e.key !== 'Tab' || !dialog) return;
    const items = [...dialog.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
      (el) => el.offsetParent !== null,
    );
    if (items.length === 0) {
      e.preventDefault();
      return;
    }
    const first = items[0]!;
    const last = items[items.length - 1]!;
    if (e.shiftKey && (document.activeElement === first || document.activeElement === dialog)) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }

  // Back closes the dialog, not the page under it.
  $effect(() => {
    if (open) return untrack(() => closeOnBack(() => oncancel()));
  });
</script>

{#if open}
  <div
    class="scrim"
    transition:fade={{ duration: 160 }}
    onclick={oncancel}
    role="presentation"
  ></div>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-label={title}
    bind:this={dialog}
    transition:scale={{ start: 0.96, duration: 200, easing: cubicOut }}
    onkeydown={handleKeydown}
    tabindex="-1"
    style="--w:{width}px"
  >
    <h2>{title}</h2>
    {#if children}<div class="body">{@render children()}</div>{/if}
    <div class="actions">
      <Button variant="ghost" onclick={oncancel}>{t('common.cancel')}</Button>
      {#if onsecondary}
        <Button variant="secondary" onclick={onsecondary}>{secondaryLabel}</Button>
      {/if}
      {#if onconfirm}
        <Button variant={danger ? 'danger' : 'primary'} loading={busy} onclick={onconfirm}>
          {confirmLabel ?? t('common.confirm')}
        </Button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: var(--scrim);
    backdrop-filter: blur(2px);
    z-index: 1000;
  }
  .dialog {
    position: fixed;
    left: 50%;
    top: 50%;
    translate: -50% -50%;
    z-index: 1001;
    width: min(var(--w), calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    overflow-y: auto;
    padding: 20px;
    border-radius: var(--radius-lg);
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-lg);
    outline: none;
  }
  h2 {
    font-size: var(--fs-lg);
    font-weight: 700;
    margin-bottom: 8px;
  }
  .body {
    color: var(--text-dim);
    font-size: var(--fs-md);
    display: grid;
    gap: 12px;
  }
  /* Buttons wrap onto a second line rather than run past the edge. */
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 20px;
  }
</style>
