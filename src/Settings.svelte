<script lang="ts">
  import { version } from '../package.json';
  import Icon from './lib/Icon.svelte';
  import SortableList from './lib/SortableList.svelte';
  import { MAX_TOOLS, menuFor, PLACES, toolsFor, type Place } from './lib/actions.ts';
  import { api, type AppEntry, type Config } from './lib/api.ts';
  import { fromEvent, label } from './lib/hotkey.ts';
  import { search } from './lib/search.ts';

  type HotkeyField = 'hotkeyTools' | 'hotkeyApps';
  const TABS = [
    ['tools', 'Ferramentas'],
    ['apps', 'Apps'],
    ['general', 'Geral'],
  ] as const;
  const HOTKEYS: [HotkeyField, string][] = [
    ['hotkeyTools', 'Abrir as ferramentas do Windows'],
    ['hotkeyApps', 'Abrir os apps'],
  ];

  let config = $state.raw<Config | null>(null);
  let problem = $state<string | null>(null);
  let tab = $state<(typeof TABS)[number][0]>('tools');
  let place = $state<Place>('desktop');
  let recording = $state<HotkeyField | null>(null);
  let installed = $state.raw<{ id: string; name: string }[]>([]);
  let pinned = $state.raw<AppEntry[]>([]);
  let hidden = $state.raw<AppEntry[]>([]);
  let used = $state.raw<AppEntry[]>([]);
  let query = $state('');
  let found = $state.raw<AppEntry[]>([]);

  const chosen = $derived(config ? menuFor(place, config.menus[place]) : []);
  const available = $derived(toolsFor(place).filter((tool) => !chosen.includes(tool)));

  async function load() {
    config = await api.getConfig();
    problem = await api.hotkeyProblem();
    await loadApps();
    installed = await api.installedApps();
  }

  async function loadApps() {
    if (!config) return;
    const menu = await api.appsMenu();
    [pinned, hidden] = await Promise.all([api.appEntries(config.pinned), api.appEntries(config.hidden)]);
    used = menu.ring.filter(({ id }) => !config!.pinned.includes(id));
  }

  async function save(change: Partial<Config>) {
    const next = { ...config!, ...change };
    try {
      await api.saveConfig(next);
      config = next;
      problem = null;
      if (change.pinned || change.hidden) await loadApps();
    } catch (error) {
      problem = String(error);
    }
  }

  const saveMenu = (ids: string[]) => save({ menus: { ...config!.menus, [place]: ids } });

  function resetMenu() {
    const { [place]: _, ...menus } = config!.menus;
    void save({ menus });
  }

  function pin(id: string) {
    query = '';
    found = [];
    void save({ pinned: [...config!.pinned, id], hidden: config!.hidden.filter((other) => other !== id) });
  }

  async function find() {
    const wanted = query;
    const free = installed.filter(({ id }) => !config!.pinned.includes(id));
    const entries = wanted.trim() ? await api.appEntries(search(free, wanted).slice(0, 6).map(({ id }) => id)) : [];
    if (query === wanted) found = entries;
  }

  async function record(field: HotkeyField | null) {
    if (recording === field) return;
    recording = field;
    try {
      await api.pauseHotkeys(field !== null);
    } catch (error) {
      problem = String(error);
    }
  }

  async function onkeydown(event: KeyboardEvent) {
    if (!recording) return;
    event.preventDefault();
    if (event.key === 'Escape') return record(null);
    const keys = fromEvent(event);
    if (!keys) return;
    const field = recording;
    recording = null;
    // Salvar já religa os atalhos: os novos, ou os antigos se o Windows recusar.
    await save({ [field]: keys });
  }

  void load();
</script>

<svelte:window {onkeydown} onblur={() => record(null)} />

{#snippet image(app: { icon?: string | null })}
  {#if app.icon}<img src={app.icon} alt="" />{:else}<Icon name="app-window" size={22} />{/if}
{/snippet}

<div class="page">
  <nav>
    {#each TABS as [id, name] (id)}
      <button aria-current={tab === id ? 'page' : undefined} onclick={() => (tab = id)}>{name}</button>
    {/each}
    <small>Darkroom {version}</small>
  </nav>

  <main>
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}

    {#if !config}
      <p>Carregando…</p>
    {:else if tab === 'tools'}
      <h1>Ferramentas <kbd>{label(config.hotkeyTools)}</kbd></h1>
      <p>O menu muda conforme a janela embaixo do cursor. Escolha o que aparece em cada lugar.</p>
      <div class="places" role="group" aria-label="Lugar">
        {#each PLACES as { id, name } (id)}
          <button aria-pressed={place === id} onclick={() => (place = id)}>{name}</button>
        {/each}
      </div>
      <SortableList items={chosen} onchange={saveMenu}>
        {#snippet icon(tool)}<Icon name={tool.icon} size={20} />{/snippet}
      </SortableList>
      {#if config.menus[place]}
        <button class="link" onclick={resetMenu}>Voltar ao padrão</button>
      {/if}
      <h2>Adicionar</h2>
      {#if chosen.length >= MAX_TOOLS}
        <p>O menu está cheio: cabem {MAX_TOOLS} atalhos. Tire um para colocar outro.</p>
      {:else}
        <div class="add">
          {#each available as tool (tool.id)}
            <button onclick={() => saveMenu([...chosen.map(({ id }) => id), tool.id])}>
              <Icon name={tool.icon} size={20} />
              {tool.name}
            </button>
          {/each}
        </div>
      {/if}
    {:else if tab === 'apps'}
      <h1>Apps <kbd>{label(config.hotkeyApps)}</kbd></h1>
      <p>Os fixados vêm primeiro e os mais usados completam o anel. A contagem fica só neste PC.</p>
      <h2>Fixados</h2>
      {#if pinned.length}
        <SortableList items={pinned} onchange={(ids) => save({ pinned: ids })}>
          {#snippet icon(app)}{@render image(app)}{/snippet}
        </SortableList>
      {/if}
      <label class="search">
        <Icon name="magnifying-glass" size={18} />
        <input placeholder="Procurar um app para fixar" bind:value={query} oninput={find} />
      </label>
      {#each found as app (app.id)}
        <div class="app">
          {@render image(app)}<span>{app.name}</span><button onclick={() => pin(app.id)}>Fixar</button>
        </div>
      {/each}

      <h2>Mais usados</h2>
      {#each used as app (app.id)}
        <div class="app">
          {@render image(app)}<span>{app.name}</span>
          <button onclick={() => pin(app.id)}>Fixar</button>
          <button onclick={() => save({ hidden: [...config!.hidden, app.id] })}>Esconder</button>
        </div>
      {:else}
        <p>Ainda não há uso suficiente para mostrar.</p>
      {/each}

      {#if hidden.length}
        <h2>Escondidos</h2>
        {#each hidden as app (app.id)}
          <div class="app">
            {@render image(app)}<span>{app.name}</span>
            <button onclick={() => save({ hidden: config!.hidden.filter((id) => id !== app.id) })}>Mostrar</button>
          </div>
        {/each}
      {/if}
    {:else}
      <h1>Geral</h1>
      {#each HOTKEYS as [field, name] (field)}
        <div class="setting">
          <span>{name}</span>
          <button class="keys" aria-pressed={recording === field} onclick={() => record(field)}>
            {recording === field ? 'Aperte as teclas…' : label(config[field])}
          </button>
        </div>
      {/each}
      <label class="setting">
        <span>Iniciar com o Windows</span>
        <input
          type="checkbox"
          checked={config.autostart}
          onchange={(event) => save({ autostart: event.currentTarget.checked })}
        />
      </label>
      <h2>Como usar</h2>
      <ul>
        <li>Segure o atalho, aponte e solte para executar.</li>
        <li>Um toque rápido deixa o menu aberto para clicar. Esc fecha.</li>
        <li>Role a roda do mouse no centro para mudar o volume.</li>
        <li>Digite com o menu aberto para buscar.</li>
      </ul>
    {/if}
  </main>
</div>

<style>
  .page {
    display: grid;
    grid-template-columns: 200px 1fr;
    height: 100vh;
  }

  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 12px 0 12px 12px;
    padding: 12px;
    border-radius: 18px;
    background: var(--surface);
    box-shadow:
      inset 0 0 0 1px var(--line),
      inset 0 1px 0 var(--line),
      0 4px 18px rgb(0 0 0 / 18%);
  }

  nav button {
    padding: 9px 14px;
    border: 0;
    border-radius: 16px;
    background: none;
    text-align: left;
    color: var(--muted);
  }

  nav button:hover,
  nav [aria-current] {
    background: var(--raised);
    color: var(--text);
  }

  nav small {
    margin-top: auto;
    padding: 0 12px;
    color: var(--muted);
  }

  main {
    padding: 24px 32px 40px;
    overflow-y: auto;
  }

  main > :global(*) {
    max-width: 580px;
  }

  h1 {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 0 0 6px;
    font: 600 22px/1.3 'Segoe UI Variable Display', 'Segoe UI', sans-serif;
  }

  h2 {
    margin: 28px 0 8px;
    font-size: 15px;
    font-weight: 600;
  }

  p,
  li {
    margin: 0 0 8px;
    line-height: 1.5;
    color: var(--muted);
  }

  ul {
    margin: 0;
    padding-left: 18px;
  }

  kbd {
    padding: 2px 8px;
    border: 1px solid var(--line);
    border-radius: 6px;
    font: 13px 'Segoe UI', sans-serif;
    color: var(--muted);
  }

  .problem {
    padding: 10px 14px;
    border: 1px solid var(--safelight);
    border-radius: 12px;
    color: var(--text);
  }

  .places {
    display: flex;
    gap: 4px;
    margin: 16px 0 8px;
    padding: 4px;
    border-radius: 20px;
    background: var(--surface);
  }

  .places button {
    flex: 1;
    padding: 7px 8px;
    border: 0;
    border-radius: 16px;
    background: none;
    color: var(--muted);
  }

  .places [aria-pressed='true'] {
    background: var(--raised);
    color: var(--text);
  }

  .link {
    margin-top: 10px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .link:hover {
    color: var(--text);
  }

  .add {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }

  .add button {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: none;
    text-align: left;
  }

  .add button:hover {
    background: var(--raised);
  }

  img {
    width: 22px;
    height: 22px;
  }

  .search {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 10px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: 18px;
    color: var(--muted);
  }

  .search:focus-within {
    border-color: var(--muted);
  }

  .search input {
    flex: 1;
    padding: 9px 0;
    border: 0;
    outline: 0;
    background: none;
    color: var(--text);
  }

  .app,
  .setting {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
    padding: 0 6px;
    border-bottom: 1px solid var(--line);
  }

  .app span,
  .setting span {
    flex: 1;
  }

  .app button,
  .keys {
    padding: 5px 12px;
    border: 1px solid var(--line);
    border-radius: 14px;
    background: none;
  }

  .app button:hover,
  .keys:hover {
    background: var(--raised);
  }

  .keys[aria-pressed='true'] {
    border-color: var(--text);
  }

  input[type='checkbox'] {
    width: 18px;
    height: 18px;
    accent-color: var(--text);
  }
</style>
