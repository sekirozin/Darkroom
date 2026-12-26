<script lang="ts" generics="T extends { id: string; name: string }">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';

  interface Props {
    items: T[];
    icon: Snippet<[T]>;
    onchange: (ids: string[]) => void;
  }
  let { items, icon, onchange }: Props = $props();
  let dragged = $state<number | null>(null);
  let over = $state<number | null>(null);

  function move(from: number, to: number) {
    const ids = items.map(({ id }) => id);
    ids.splice(to, 0, ...ids.splice(from, 1));
    onchange(ids);
  }

  function drop() {
    if (dragged !== null && over !== null && dragged !== over) move(dragged, over);
    dragged = over = null;
  }
</script>

<ol>
  {#each items as item, index (item.id)}
    <li
      draggable="true"
      class={{ dragged: dragged === index, over: over === index && dragged !== index }}
      ondragstart={() => (dragged = index)}
      ondragover={(event) => {
        event.preventDefault();
        over = index;
      }}
      ondrop={drop}
      ondragend={() => (dragged = over = null)}
    >
      <span class="grip"><Icon name="dots-six-vertical" size={18} /></span>
      {@render icon(item)}
      <span class="name">{item.name}</span>
      <button aria-label="Subir {item.name}" disabled={index === 0} onclick={() => move(index, index - 1)}>
        <Icon name="arrow-up" size={16} />
      </button>
      <button
        aria-label="Descer {item.name}"
        disabled={index === items.length - 1}
        onclick={() => move(index, index + 1)}
      >
        <Icon name="arrow-down" size={16} />
      </button>
      <button
        aria-label="Tirar {item.name}"
        onclick={() => onchange(items.filter(({ id }) => id !== item.id).map(({ id }) => id))}
      >
        <Icon name="x" size={16} />
      </button>
    </li>
  {/each}
</ol>

<style>
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 42px;
    padding: 0 6px;
    border-bottom: 1px solid var(--line);
  }

  .dragged {
    opacity: 0.4;
  }

  .over {
    background: var(--raised);
  }

  .grip {
    display: flex;
    color: var(--muted);
    cursor: grab;
  }

  .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  button {
    display: flex;
    padding: 6px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--muted);
  }

  button:hover:enabled {
    background: var(--raised);
    color: var(--text);
  }

  button:disabled {
    opacity: 0.3;
  }
</style>
