<script lang="ts">
  import { describeError } from '../../ui/state/errors';
  import { fade } from 'svelte/transition';
  import { api, copyText, openUrl } from '../../lib/api';
  import { htmlToText } from '../../lib/text';
  import { pageUrls, serviceLabel } from '../../lib/urls';
  import {
    FILE_CATEGORIES,
    type FileCategory,
    type JobOverrides,
    type PostView,
  } from '../../lib/types';
  import { app, fmt, t } from '../../ui/state/app.svelte';
  import { openLink } from '../../ui/state/router.svelte';
  import { toast } from '../../ui/state/toasts.svelte';
  import Avatar from '../../ui/components/Avatar.svelte';
  import Button from '../../ui/components/Button.svelte';
  import Chip from '../../ui/components/Chip.svelte';
  import Empty from '../../ui/components/Empty.svelte';
  import Icon from '../../ui/components/Icon.svelte';
  import IconButton from '../../ui/components/IconButton.svelte';
  import Segmented from '../../ui/components/Segmented.svelte';
  import Spinner from '../../ui/components/Spinner.svelte';
  import DownloadBar from './DownloadBar.svelte';
  import { queueJob } from './queue';
  import FileTile from './FileTile.svelte';
  import Lightbox from './Lightbox.svelte';
  import { rememberRecent } from './batch.svelte';

  let {
    service,
    creatorId,
    postId,
    ontitle,
  }: {
    service: string;
    creatorId: string;
    postId: string;
    /** Called with the post's title once it is known. */
    ontitle?: (title: string) => void;
  } = $props();

  let view = $state<PostView | null>(null);
  let error = $state<string | null>(null);
  let selected = $state(new Set<number>());
  let filter = $state<Set<FileCategory>>(new Set());
  let hideDownloaded = $state(false);
  let tab = $state<'files' | 'text' | 'links'>('files');
  let busy = $state(false);
  let favorite = $state(false);
  let lastIndex: number | null = null;

  const post = $derived(view?.post ?? null);
  const known = $derived(new Set(view?.known ?? []));
  const counts = $derived.by(() => {
    const result = new Map<FileCategory, number>();
    for (const file of post?.files ?? [])
      result.set(file.category, (result.get(file.category) ?? 0) + 1);
    return result;
  });
  const visible = $derived(
    (post?.files ?? []).filter(
      (f) =>
        (filter.size === 0 || filter.has(f.category)) &&
        !(hideDownloaded && f.hash && known.has(f.hash)),
    ),
  );
  const allVisibleSelected = $derived(
    visible.length > 0 && visible.every((f) => selected.has(f.index)),
  );
  const text = $derived(post ? htmlToText(post.contentHtml) : '');
  const outside = $derived(post?.links ?? []);
  const passwords = $derived(post?.passwords ?? []);
  const FILE_EXT_RE =
    /\.(zip|rar|7z|png|jpe?g|gif|webp|mp4|webm|mkv|mov|mp3|wav|flac|pdf|psd|clip|txt)$/i;
  /** Hosts the app can download from (the Rust side decides for real). */
  const canDownload = (url: string) => {
    try {
      const parsed = new URL(url);
      if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return false;
      const host = parsed.hostname.replace(/^www\./, '').toLowerCase();
      return (
        /(^|\.)(mega\.(nz|co\.nz|io)|dropbox\.com|pixeldrain\.com|gofile\.io|mediafire\.com|catbox\.moe)$/i.test(
          host,
        ) ||
        host === 'db.tt' ||
        /^(drive|docs|drive\.usercontent)\.google\.com$/i.test(host) ||
        FILE_EXT_RE.test(parsed.pathname)
      );
    } catch {
      return false;
    }
  };
  const hostOf = (url: string) => {
    try {
      return new URL(url).hostname.replace(/^www\./, '');
    } catch {
      return url;
    }
  };

  async function copyAll() {
    const lines = [...outside];
    if (passwords.length) lines.push('', ...passwords);
    await copyText(lines.join('\n'));
    toast(t('common.copied'), 'success', { duration: 1400 });
  }

  /** Downloads the files behind one outside link into the post's folder. */
  async function downloadLink(url: string) {
    if (!post) return;
    await queueJob(
      {
        kind: 'posts',
        title: post.title || post.id,
        creator: view?.creator
          ? { service: view.creator.service, id: view.creator.id, name: view.creator.name }
          : null,
        posts: [{ post: { ...post, links: [url] }, fileIndexes: [] }],
        options: { downloadLinks: true, saveContent: 'none', saveMetadata: false },
      },
      t('toast.queuedLink'),
    );
  }

  async function copyOne(value: string) {
    await copyText(value);
    toast(t('common.copied'), 'success', { duration: 1400 });
  }
  const previewOnly = $derived((post?.files ?? []).filter((f) => f.previewOnly).length);
  const creatorName = $derived(view?.creator?.name ?? post?.creatorId ?? '');

  // Bumped for every post opened: a late answer for an earlier one (quick
  // taps on the next and previous buttons) is dropped.
  let generation = 0;

  async function load() {
    const current = ++generation;
    error = null;
    view = null;
    try {
      const loaded = await api.getPost(service, creatorId, postId);
      if (current !== generation) return;
      view = loaded;
      favorite = loaded.favorite;
      const fast = app.settings.fastMode;
      selected = new Set(
        loaded.post.files
          .filter((f) => fast || app.settings.categories[f.category])
          .map((f) => f.index),
      );
      rememberRecent({
        url: loaded.post.url,
        title: loaded.post.title || loaded.post.id,
        kind: 'post',
        at: Date.now(),
      });
      ontitle?.(loaded.post.title || loaded.post.id);
    } catch (e) {
      if (current === generation) error = describeError(e);
    }
  }

  $effect(() => {
    void [service, creatorId, postId];
    void load();
  });

  function toggleFilter(category: FileCategory) {
    const next = new Set(filter);
    if (next.has(category)) next.delete(category);
    else next.add(category);
    filter = next;
  }

  // Images (and anything with a thumbnail) can be looked at in the viewer,
  // and videos played there, straight from the site.
  const viewable = $derived(
    visible.filter((f) => f.thumbnailUrl || (f.category === 'video' && f.url && !f.previewOnly)),
  );
  let viewing = $state<number | null>(null);

  function toggleOne(index: number) {
    const next = new Set(selected);
    if (next.has(index)) next.delete(index);
    else next.add(index);
    selected = next;
  }

  function onselect(index: number, event: MouseEvent) {
    const next = new Set(selected);
    const position = visible.findIndex((f) => f.index === index);
    if (event.shiftKey && lastIndex !== null) {
      const from = visible.findIndex((f) => f.index === lastIndex);
      const [a, b] = from < position ? [from, position] : [position, from];
      const on = !selected.has(index);
      for (const f of visible.slice(a, b + 1)) {
        if (on) next.add(f.index);
        else next.delete(f.index);
      }
    } else if (next.has(index)) next.delete(index);
    else next.add(index);
    lastIndex = index;
    selected = next;
  }

  function selectVisible(on: boolean) {
    const next = new Set(selected);
    for (const f of visible) {
      if (on) next.add(f.index);
      else next.delete(f.index);
    }
    selected = next;
  }

  function invert() {
    const next = new Set<number>();
    for (const f of post?.files ?? []) if (!selected.has(f.index)) next.add(f.index);
    selected = next;
  }

  async function download(options: JobOverrides) {
    if (!post) return;
    const fileIndexes = [...selected].sort((a, b) => a - b);
    // No file picked and the text unticked: there is nothing to save.
    if (!fileIndexes.length && options.saveContent === 'none') {
      toast(t('post.nothingToSave'), 'warning');
      return;
    }
    busy = true;
    await queueJob(
      {
        kind: 'posts',
        title: post.title || post.id,
        creator: { service: post.service, id: post.creatorId, name: creatorName },
        posts: [{ post, fileIndexes }],
        options,
      },
      fileIndexes.length
        ? t('toast.queuedFiles', { count: fileIndexes.length })
        : t('toast.queuedPost'),
      post.files.find((f) => selected.has(f.index) && f.url)?.url,
    );
    busy = false;
  }

  async function toggleFavorite() {
    if (!post) return;
    try {
      if (favorite) {
        await api.removeFavorites([`p:${post.service}:${post.creatorId}:${post.id}`]);
        favorite = false;
        toast(t('favorites.removed'), 'info');
      } else {
        await api.addFavorite({
          service: post.service,
          creatorId: post.creatorId,
          postId: post.id,
          title: post.title || post.id,
          creatorName,
        });
        favorite = true;
        toast(t('favorites.added'), 'success');
      }
    } catch (e) {
      toast(describeError(e), 'error');
    }
  }

  async function copy() {
    await copyText(text);
    toast(t('common.copied'), 'success');
  }
</script>

{#if error}
  <Empty
    icon="cloudOff"
    title={t('post.loadFailed')}
    body={error === 'not-found' ? t('error.notFound') : error}
  >
    <Button icon="retry" onclick={load}>{t('common.retry')}</Button>
  </Empty>
{:else if !post || !view}
  <div class="loading"><Spinner size={22} /><span>{t('post.loading')}</span></div>
{:else}
  <article class="post" in:fade={{ duration: 200 }}>
    <header class="intro">
      <button
        class="avatar-btn"
        aria-label={t('browse.openCreator')}
        onclick={() => openLink(pageUrls.creator(post.service, post.creatorId))}
        data-tip={t('browse.openCreator')}
      >
        <Avatar
          src={view.creator?.iconUrl}
          name={view.creator?.name ?? post.creatorId}
          size={56}
          radius="16px"
        />
      </button>
      <div class="meta">
        <h2 class="title selectable" title={post.title}>{post.title || t('common.untitled')}</h2>
        <!-- Parts wrap as a whole, each separator ending its line. -->
        <p class="sub">
          <span class="part creator">
            <button
              class="crumb"
              onclick={() => openLink(pageUrls.creator(post.service, post.creatorId))}
            >
              {creatorName}
            </button><span class="sep">/</span>
          </span>
          <span class="part">{serviceLabel(post.service)}<span class="sep">/</span></span>
          {#if post.published}
            <span class="part">{fmt.date(post.published)}<span class="sep">/</span></span>
          {/if}
          <span class="part">{t('post.files', { count: post.files.length })}</span>
        </p>
        {#if post.tags.length}
          <div class="tags">
            {#each post.tags.slice(0, 12) as tag, i (`${tag}:${i}`)}<span class="tag">
                #{tag}
              </span>{/each}
          </div>
        {/if}
      </div>
      <div class="head-actions">
        {#if post.prevId}
          <IconButton
            icon="chevronLeft"
            label={t('browse.newerPost')}
            onclick={() =>
              openLink(pageUrls.post(post.service, post.creatorId, post.prevId as string))}
          />
        {/if}
        {#if post.nextId}
          <IconButton
            icon="chevronRight"
            label={t('browse.olderPost')}
            onclick={() =>
              openLink(pageUrls.post(post.service, post.creatorId, post.nextId as string))}
          />
        {/if}
        <IconButton
          icon={favorite ? 'star' : 'starOutline'}
          active={favorite}
          label={favorite ? t('favorites.remove') : t('favorites.add')}
          onclick={toggleFavorite}
        />
        <IconButton
          icon="external"
          label={t('browse.openSite')}
          tipSide="left"
          onclick={() => openUrl(post.url)}
        />
      </div>
    </header>

    <div class="tabs">
      <Segmented
        label={t('post.view')}
        size="sm"
        bind:value={tab}
        options={[
          { value: 'files', label: t('post.files', { count: post.files.length }), icon: 'layers' },
          { value: 'text', label: t('post.text'), icon: 'text' },
          ...(outside.length || passwords.length
            ? [
                {
                  value: 'links' as const,
                  label: t('post.links', { count: outside.length + passwords.length }),
                  icon: 'link' as const,
                },
              ]
            : []),
        ]}
      />
      {#if tab === 'files' && post.files.length}
        <div class="sel">
          <span class="mono-num faint">
            {t('post.selected', { count: selected.size, total: post.files.length })}
          </span>
          <IconButton
            size="sm"
            icon={allVisibleSelected ? 'selectNone' : 'selectAll'}
            label={allVisibleSelected ? t('common.selectNone') : t('common.selectAll')}
            onclick={() => selectVisible(!allVisibleSelected)}
          />
          <IconButton
            size="sm"
            icon="invert"
            label={t('common.invert')}
            tipSide="left"
            onclick={invert}
          />
        </div>
      {/if}
    </div>

    {#if tab === 'files'}
      {#if post.files.length === 0}
        <Empty compact icon="file" title={t('post.noFiles')} body={t('post.noFilesHint')} />
      {:else}
        <div class="filters">
          {#each FILE_CATEGORIES.filter((c) => counts.has(c)) as category (category)}
            <Chip
              label={t(`category.${category}`)}
              count={counts.get(category)}
              active={filter.has(category)}
              onclick={() => toggleFilter(category)}
            />
          {/each}
          {#if known.size}
            <Chip
              icon="eyeOff"
              label={t('post.hideDownloaded')}
              active={hideDownloaded}
              onclick={() => (hideDownloaded = !hideDownloaded)}
            />
          {/if}
        </div>
        {#if previewOnly}
          <p class="notice">
            <Icon name="info" />
            {app.settings.previewOnly === 'relay'
              ? t('post.previewNoticeRelay', { count: previewOnly })
              : t('post.previewNotice', { count: previewOnly })}
          </p>
        {/if}
        <div
          class="grid"
          role="listbox"
          aria-multiselectable="true"
          aria-label={t('post.filesLabel')}
        >
          {#each visible as file (file.index)}
            <FileTile
              {file}
              selected={selected.has(file.index)}
              downloaded={Boolean(file.hash && known.has(file.hash))}
              relay={file.previewOnly ? app.settings.previewOnly === 'relay' : null}
              onselect={(e) => onselect(file.index, e)}
              onpreview={() => (viewing = viewable.findIndex((f) => f.index === file.index))}
            />
          {/each}
        </div>
      {/if}
    {:else if tab === 'links'}
      <p class="notice"><Icon name="info" />{t('post.linksHint')}</p>
      <div class="text-actions">
        <Button size="sm" variant="ghost" icon="copy" onclick={copyAll}>{t('post.copyAll')}</Button>
      </div>
      <ul class="links">
        {#each outside as url (url)}
          <li>
            <Icon name="link" />
            <span class="host">{hostOf(url)}</span>
            <span class="url truncate selectable" title={url}>{url}</span>
            {#if canDownload(url)}
              <IconButton
                size="sm"
                icon="download"
                label={t('post.downloadLink')}
                onclick={() => downloadLink(url)}
              />
            {/if}
            <IconButton
              size="sm"
              icon="copy"
              label={t('common.copy')}
              onclick={() => copyOne(url)}
            />
            <IconButton
              size="sm"
              icon="external"
              label={t('browse.openSite')}
              tipSide="left"
              onclick={() => openUrl(url)}
            />
          </li>
        {/each}
        {#each passwords as password (password)}
          <li>
            <Icon name="lock" />
            <span class="host">{t('post.password')}</span>
            <code class="url truncate selectable">{password}</code>
            <IconButton
              size="sm"
              icon="copy"
              label={t('common.copy')}
              tipSide="left"
              onclick={() => copyOne(password)}
            />
          </li>
        {/each}
      </ul>
    {:else if text}
      <div class="text-actions">
        <Button size="sm" variant="ghost" icon="copy" onclick={copy}>{t('common.copy')}</Button>
      </div>
      <pre class="text selectable">{text}</pre>
    {:else}
      <Empty compact icon="text" title={t('post.noText')} />
    {/if}

    <Lightbox
      files={viewable}
      index={viewing}
      {selected}
      onindex={(i) => (viewing = i)}
      ontoggle={toggleOne}
    />

    <DownloadBar
      label={selected.size
        ? t('post.download', { count: selected.size })
        : t('post.downloadNothing')}
      disabled={selected.size === 0 && !text}
      {busy}
      ondownload={download}
    />
  </article>
{/if}

<style>
  .loading {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 80px 0;
    color: var(--text-dim);
  }
  .post {
    display: grid;
    /* One column no wider than the window, whatever a row would like. */
    grid-template-columns: minmax(0, 1fr);
    gap: 16px;
  }
  .intro {
    display: flex;
    gap: 16px;
    align-items: flex-start;
  }
  .avatar-btn {
    display: block;
    line-height: 0;
    padding: 0;
    border: 0;
    background: none;
    border-radius: 16px;
  }
  .meta {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 4px;
  }
  .title {
    font-size: var(--fs-xl);
    font-weight: 700;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }
  .sub {
    display: flex;
    flex-wrap: wrap;
    color: var(--text-dim);
    font-size: var(--fs-sm);
  }
  .part {
    white-space: nowrap;
  }
  /* A long name wraps inside its button; the slash stays after it. */
  .part.creator {
    display: inline-flex;
    align-items: baseline;
    min-width: 0;
    max-width: 100%;
  }
  .part.creator .crumb {
    min-width: 0;
    text-align: start;
    overflow-wrap: anywhere;
  }
  .part.creator .sep {
    flex: none;
  }
  .crumb {
    border: 0;
    background: none;
    padding: 0;
    color: var(--accent-strong);
    font-weight: 600;
  }
  .crumb:hover {
    text-decoration: underline;
  }
  .sep {
    margin: 0 7px;
    color: var(--text-faint);
  }
  .links {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .links li {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 8px 10px;
    border-radius: var(--radius-md);
    background: var(--bg-elev);
    border: 1px solid var(--border);
  }
  .links .host {
    flex: none;
    font-weight: 600;
    font-size: var(--fs-sm);
  }
  .links .url {
    flex: 1;
    min-width: 0;
    color: var(--text-dim);
    font-size: var(--fs-sm);
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
    margin-top: 2px;
  }
  .tag {
    font-size: var(--fs-xs);
    color: var(--text-faint);
  }
  .head-actions {
    display: flex;
    gap: 2px;
    flex: none;
  }
  /* Phones: the creator, the date and the buttons on one row beside a
     smaller picture, and the title under them across the whole width. */
  @media (max-width: 760px) {
    .intro {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr) auto;
      grid-template-areas:
        'avatar sub actions'
        'title title title'
        'tags tags tags';
      gap: 10px 12px;
      align-items: center;
    }
    .meta {
      display: contents;
    }
    .avatar-btn {
      grid-area: avatar;
    }
    .avatar-btn :global(.avatar) {
      width: 44px;
      height: 44px;
      border-radius: 12px;
    }
    .sub {
      grid-area: sub;
      line-height: 1.45;
    }
    .title {
      grid-area: title;
    }
    .tags {
      grid-area: tags;
      margin-top: -4px;
    }
    .head-actions {
      grid-area: actions;
    }
  }
  /* Narrow phones: the buttons go under the byline, which keeps the width. */
  @media (max-width: 400px) {
    .intro {
      grid-template-columns: auto minmax(0, 1fr);
      grid-template-areas:
        'avatar sub'
        'avatar actions'
        'title title'
        'tags tags';
      gap: 6px 12px;
    }
    .avatar-btn {
      align-self: start;
    }
    .head-actions {
      justify-self: start;
      margin-left: -6px;
    }
  }
  /* The same with large system text (App.svelte). */
  :global(.tight) .intro {
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-areas:
      'avatar sub'
      'avatar actions'
      'title title'
      'tags tags';
    gap: 6px 12px;
  }
  :global(.tight) .avatar-btn {
    align-self: start;
  }
  :global(.tight) .head-actions {
    justify-self: start;
    margin-left: -6px;
  }
  .tabs {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
  .sel {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-sm);
  }
  .sel span {
    margin-right: 6px;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .notice {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--accent-softer);
    border: 1px solid color-mix(in srgb, var(--accent) 25%, transparent);
    color: var(--text-dim);
    font-size: var(--fs-sm);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 10px;
  }
  .text-actions {
    display: flex;
    justify-content: flex-end;
    margin-bottom: -8px;
  }
  .text {
    margin: 0;
    padding: 16px 18px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--border);
    background: var(--bg-elev);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font: inherit;
    font-size: var(--fs-md);
    line-height: 1.7;
    color: var(--text);
    max-height: 60vh;
    overflow-y: auto;
  }
</style>
