<script lang="ts">
  import { untrack } from 'svelte';
  import { fade } from 'svelte/transition';
  import { openUrl } from '../../lib/api';
  import type { PostFile } from '../../lib/types';
  import { t } from '../../ui/state/app.svelte';
  import { closeOnBack } from '../../ui/state/back';
  import Icon from '../../ui/components/Icon.svelte';
  import IconButton from '../../ui/components/IconButton.svelte';
  import Spinner from '../../ui/components/Spinner.svelte';
  import FullscreenButton from '../../ui/components/FullscreenButton.svelte';
  import ZoomImage from '../../ui/components/ZoomImage.svelte';

  interface Props {
    /** Images that can be shown, in order. */
    files: PostFile[];
    /** Index into `files` of the one shown, or null when closed. */
    index: number | null;
    selected: Set<number>;
    onindex: (index: number | null) => void;
    ontoggle: (fileIndex: number) => void;
  }

  let { files, index, selected, onindex, ontoggle }: Props = $props();

  const file = $derived(index === null ? null : (files[index] ?? null));

  // Back closes the viewer, not the post under it.
  const shown = $derived(index !== null);
  $effect(() => {
    if (shown) return untrack(() => closeOnBack(() => onindex(null)));
  });
  // The full image when the site has it. The thumbnail shows at once and
  // the full image replaces it once it arrives; when the media server is
  // down the thumbnail simply stays, with a note saying so.
  const full = $derived(
    file && file.category === 'image' && file.url && !file.previewOnly ? file.url : null,
  );
  const thumb = $derived(file?.thumbnailUrl ?? null);
  /** A video plays straight from the site's media server. */
  const clip = $derived(
    file && file.category === 'video' && file.url && !file.previewOnly ? file.url : null,
  );
  type Load = 'loading' | 'ready' | 'failed';
  let fullState = $state<Load>('loading');
  let thumbState = $state<Load>('loading');

  $effect(() => {
    void file;
    fullState = full || clip ? 'loading' : 'failed';
    thumbState = thumb ? 'loading' : 'failed';
  });

  const showFull = $derived(!!(full || clip) && fullState === 'ready');
  const showThumb = $derived(!showFull && !!thumb && thumbState === 'ready');
  const waiting = $derived(
    !showFull && !showThumb && (fullState === 'loading' || thumbState === 'loading'),
  );
  const failed = $derived(fullState === 'failed' && thumbState === 'failed');
  /** Still fetching the full image over a preview already shown. */
  const upgrading = $derived(showThumb && !!full && fullState === 'loading');
  const thumbOnly = $derived(showThumb && !!full && fullState === 'failed');

  function step(delta: number) {
    if (index === null || files.length === 0) return;
    onindex((index + delta + files.length) % files.length);
  }

  const FOCUSABLE =
    'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

  let box = $state<HTMLDivElement>();
  const open = $derived(Boolean(file && (full || thumb || clip)));

  $effect(() => {
    if (!open || !box) return;
    const prev = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    box.focus({ preventScroll: true });
    return () => {
      if (prev?.isConnected) prev.focus();
    };
  });

  function onkeydown(e: KeyboardEvent) {
    if (index === null || e.altKey || e.ctrlKey || e.metaKey) return;
    // Browse keeps pages loaded out of sight; a viewer there has no say.
    if (box && !box.checkVisibility()) return;
    if (e.key === 'Tab' && box) {
      const items = [...box.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
        (el) => el.offsetParent !== null,
      );
      if (items.length === 0) {
        e.preventDefault();
        return;
      }
      const first = items[0]!;
      const last = items[items.length - 1]!;
      if (e.shiftKey && (document.activeElement === first || document.activeElement === box)) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
      e.stopPropagation();
      return;
    }
    if (e.key === 'Escape') onindex(null);
    else if (e.key === 'ArrowRight') step(1);
    else if (e.key === 'ArrowLeft') step(-1);
    else if (e.key === ' ' && file) {
      e.preventDefault();
      ontoggle(file.index);
    } else return;
    e.stopPropagation();
  }
</script>

<svelte:window {onkeydown} />

{#if file && (full || thumb || clip)}
  <div
    bind:this={box}
    class="lightbox"
    role="dialog"
    aria-modal="true"
    aria-label={file.name}
    tabindex="-1"
    transition:fade={{ duration: 140 }}
  >
    <button class="scrim" aria-label={t('common.close')} onclick={() => onindex(null)}></button>
    <header>
      <span class="name truncate selectable">{file.name}</span>
      <span class="count mono-num">{(index ?? 0) + 1} / {files.length}</span>
      <button
        class="pick"
        class:on={selected.has(file.index)}
        aria-pressed={selected.has(file.index)}
        onclick={() => ontoggle(file.index)}
      >
        <Icon name={selected.has(file.index) ? 'checkCircle' : 'plus'} />
        {selected.has(file.index) ? t('lightbox.selected') : t('lightbox.select')}
      </button>
      {#if file.url ?? file.thumbnailUrl}
        <IconButton
          icon="external"
          label={t('file.open')}
          onclick={() => openUrl((file.url ?? file.thumbnailUrl) as string)}
        />
      {/if}
      <FullscreenButton />
      <IconButton
        icon="close"
        label={t('common.close')}
        tipSide="left"
        onclick={() => onindex(null)}
      />
    </header>
    <div class="stage">
      {#if files.length > 1}
        <button class="nav prev" aria-label={t('lightbox.previous')} onclick={() => step(-1)}>
          <Icon name="chevronLeft" size={26} />
        </button>
      {/if}
      {#key file.index}
        {#if clip}
          <!-- svelte-ignore a11y_media_has_caption -->
          <video
            src={clip}
            controls
            autoplay
            playsinline
            class:gone={!showFull}
            onloadeddata={() => (fullState = 'ready')}
            onerror={() => (fullState = 'failed')}
          ></video>
        {:else}
          {#if full && !showFull}
            <!-- The full image loads out of sight, then replaces the preview. -->
            <img
              class="gone"
              src={full}
              alt=""
              onload={() => (fullState = 'ready')}
              onerror={() => (fullState = 'failed')}
            />
          {/if}
          {#if showFull && full}
            <ZoomImage
              src={full}
              alt={file.name}
              onerror={() => (fullState = 'failed')}
              onswipe={step}
            />
          {:else if thumb && thumbState !== 'failed'}
            <ZoomImage
              src={thumb}
              alt={file.name}
              onload={() => (thumbState = 'ready')}
              onerror={() => (thumbState = 'failed')}
              onswipe={step}
            />
          {/if}
        {/if}
      {/key}
      {#if waiting}<span class="state"><Spinner /></span>{/if}
      {#if failed}
        <span class="state faint">{clip ? t('lightbox.videoFailed') : t('lightbox.failed')}</span>
      {/if}
      {#if upgrading}
        <span class="note" transition:fade={{ duration: 140 }}>
          <Spinner size={12} />
          {t('lightbox.loadingFull')}
        </span>
      {:else if thumbOnly}
        <span class="note" transition:fade={{ duration: 140 }}>{t('lightbox.thumbOnly')}</span>
      {/if}
      {#if files.length > 1}
        <button class="nav next" aria-label={t('lightbox.next')} onclick={() => step(1)}>
          <Icon name="chevronRight" size={26} />
        </button>
      {/if}
    </div>
    {#if files.length > 1}
      <!-- Phones: the buttons sit under the picture, which keeps the width. -->
      <div class="pager">
        <button class="page" aria-label={t('lightbox.previous')} onclick={() => step(-1)}>
          <Icon name="chevronLeft" size={24} />
        </button>
        <button class="page" aria-label={t('lightbox.next')} onclick={() => step(1)}>
          <Icon name="chevronRight" size={24} />
        </button>
      </div>
    {/if}
    <footer class="faint">{t('lightbox.keys')}</footer>
  </div>
{/if}

<style>
  .lightbox {
    position: fixed;
    inset: 0;
    z-index: 100;
    display: grid;
    grid-template-rows: auto 1fr auto auto;
    /* One column as wide as the screen: a long file name in the header
       would otherwise widen it, and the picture with it, past the edge. */
    grid-template-columns: minmax(0, 1fr);
    color: #fff;
  }
  .scrim {
    position: absolute;
    inset: 0;
    border: 0;
    background: rgb(6 7 12 / 0.92);
    cursor: zoom-out;
  }
  header,
  .stage,
  .pager,
  footer {
    position: relative;
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
  }
  .name {
    flex: 1;
    min-width: 0;
    font-weight: 600;
  }
  .count {
    font-size: var(--fs-sm);
    opacity: 0.75;
  }
  .pick {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 12px;
    border-radius: 99px;
    border: 1px solid rgb(255 255 255 / 0.25);
    background: rgb(255 255 255 / 0.08);
    color: #fff;
    font-size: var(--fs-sm);
  }
  .pick.on {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-contrast);
  }
  .stage {
    display: grid;
    /* One cell as big as the space left, so big images and videos fit
       inside it instead of being cut off. */
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
    place-items: center;
    min-height: 0;
    padding: 0 64px;
    pointer-events: none;
  }
  .stage > * {
    pointer-events: auto;
  }
  video {
    max-width: 100%;
    max-height: 100%;
    border-radius: 6px;
    background: #000;
    box-shadow: var(--shadow-lg);
  }
  /* Loads out of sight until it can replace the preview. */
  .gone {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }
  .state {
    position: absolute;
  }
  .note {
    position: absolute;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    /* Above the picture, clear of the zoom bar at the bottom. */
    top: 10px;
    padding: 4px 12px;
    border-radius: 99px;
    background: rgb(0 0 0 / 0.6);
    font-size: var(--fs-sm);
    opacity: 0.85;
  }
  .nav {
    position: absolute;
    top: 50%;
    translate: 0 -50%;
    width: 44px;
    height: 44px;
    border-radius: 99px;
    border: 0;
    display: grid;
    place-items: center;
    background: rgb(255 255 255 / 0.1);
    color: #fff;
    transition: background-color var(--dur-fast) var(--ease);
  }
  .nav:hover {
    background: rgb(255 255 255 / 0.2);
  }
  .prev {
    left: 12px;
  }
  .next {
    right: 12px;
  }
  footer {
    padding: 8px 14px 12px;
    text-align: center;
    font-size: var(--fs-xs);
    color: rgb(255 255 255 / 0.6);
  }
  /* The keys mean nothing on a touch screen. */
  @media (hover: none) {
    footer {
      display: none;
    }
  }
  .pager {
    display: none;
  }
  /* Phones: the picture takes the whole width, the buttons go under it. */
  @media (max-width: 760px) {
    .stage {
      padding: 0;
    }
    .stage .nav {
      display: none;
    }
    .pager {
      display: flex;
      justify-content: center;
      gap: 48px;
      padding: 8px 14px 10px;
    }
    .page {
      display: grid;
      place-items: center;
      width: 48px;
      height: 44px;
      border-radius: 99px;
      border: 1px solid rgb(255 255 255 / 0.14);
      background: rgb(255 255 255 / 0.08);
      color: #fff;
    }
    .page:active {
      background: rgb(255 255 255 / 0.18);
    }
  }
</style>
