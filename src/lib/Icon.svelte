<script lang="ts">
  import { icons } from './icons.ts';

  let { name, size = 24 }: { name: string; size?: number } = $props();
</script>

<!-- Só entram os SVGs empacotados no app. -->
<span style:width="{size}px" style:height="{size}px" aria-hidden="true">{@html icons[name] ?? ''}</span>

<style>
  span {
    display: inline-flex;
    flex: none;
  }
  span :global(svg) {
    width: 100%;
    height: 100%;
    fill: currentColor;
  }
</style>
