<script lang="ts">
  let { size = 28 }: { size?: number } = $props();

  // The hand-drawn icon. Small logos use the bolder small-size drawing. The
  // base keeps it working when the interface is served from a subfolder (the
  // website's live demo).
  const base = import.meta.env.BASE_URL;
  const src = $derived(size <= 40 ? `${base}icon/48.png` : `${base}icon/128.png`);
  const srcset = $derived(size <= 40 ? `${base}icon/48.png 1x, ${base}icon/128.png 2x` : undefined);
</script>

<img class="logo" {src} {srcset} width={size} height={size} alt="" draggable="false" />

<style>
  .logo {
    flex: none;
    display: block;
    object-fit: contain;
    user-select: none;
    filter: drop-shadow(0 1px 1px rgb(0 0 0 / 0.18));
  }
</style>
