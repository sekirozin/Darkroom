<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  import Icon from './lib/Icon.svelte';
  import { drivesFor, menuFor, panelFor, TOOLS, toolsFor, type Panel } from './lib/actions.ts';
  import { api, type AppsMenu, type Drive, type Opened, type Volume } from './lib/api.ts';
  import { drawGlass, parseBackdrop, toneOf, type Backdrop, type Tone } from './lib/glass.ts';
  import { labIcon } from './lib/icons.ts';
  import { discRadius, hit, position, RINGS, type Mode, type Spot } from './lib/ring.ts';
  import { search } from './lib/search.ts';

  interface Item {
    id: string;
    name: string;
    /** Nome de um ícone do app ou endereço de uma imagem. */
    icon: string | null;
    image?: boolean;
    dim?: boolean;
  }

  /** Movimento mínimo para valer: abrir com o cursor já em cima de um ícone não o escolhe. */
  const MOVE = 8;
  /** Abaixo disso é um toque, e o menu fica aberto esperando o clique. */
  const TAP_MS = 350;
  const MAX_RESULTS = 10;
  const VOLUME_STEP = 0.02;
  const SNAPS = [
    ['top-left', 'Canto superior esquerdo'],
    ['top', 'Metade de cima'],
    ['top-right', 'Canto superior direito'],
    ['left', 'Metade esquerda'],
    ['right', 'Metade direita'],
    ['bottom-left', 'Canto inferior esquerdo'],
    ['bottom', 'Metade de baixo'],
    ['bottom-right', 'Canto inferior direito'],
  ];
  const CONFIRM: Record<string, string> = {
    shutdown: 'Desligar o computador?',
    restart: 'Reiniciar o computador?',
  };

  let opened = $state.raw<Opened | null>(null);
  let mode = $state<Mode>('tools');
  let apps = $state.raw<AppsMenu | null>(null);
  let notice = $state.raw<{ text: string; error: boolean } | null>(null);
  /** O menu e os avisos só aparecem com o vidro pronto. */
  let glass = $state.raw<{ tone: Tone; backdrop: Backdrop | null } | null>(null);
  let clock = $state('');
  let pointed = $state.raw<Spot | null>(null);
  /** A tecla do atalho ainda está abaixada. */
  let held = $state(false);
  let query = $state('');
  let results = $state.raw<Item[]>([]);
  let panel = $state<{ kind: Panel; id: string } | null>(null);
  let drives = $state.raw<Drive[] | null>(null);
  let volume = $state.raw<Volume | null>(null);
  let volumeShown = $state(false);

  let origin: { x: number; y: number } | null = null;
  let volumeTimer: ReturnType<typeof setTimeout> | undefined;
  let installed: Promise<{ id: string; name: string }[]> | null = null;

  const toItem = ({ id, name, icon }: { id: string; name: string; icon: string }): Item => ({ id, name, icon });
  const tools = $derived(opened ? menuFor(opened.place.kind, opened.tools).map(toItem) : []);
  const labItems = $derived<Item[]>(
    (apps?.lab ?? []).map(({ id, name, available }) => ({
      id,
      name: available ? name : `Instalar ${name}`,
      icon: labIcon(id),
      image: true,
      dim: !available,
    })),
  );
  const rings = $derived.by<Item[][]>(() => {
    if (query) return mode === 'tools' ? [results] : [results, []];
    if (mode === 'tools') return [tools];
    return [(apps?.ring ?? []).map((app) => ({ ...app, image: true })), labItems];
  });
  const current = $derived(pointed ? rings[pointed.ring]?.[pointed.index] : undefined);

  function open(next: Opened) {
    reset();
    opened = next;
    apps = next.apps;
    mode = next.mode;
    held = true;
    void loadGlass();
    clock = new Date().toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' });
  }

  async function loadGlass() {
    const shown = opened ?? notice;
    const backdrop = parseBackdrop(await api.backdrop());
    // O menu pode ter fechado, ou aberto de novo, enquanto a foto chegava.
    if ((opened ?? notice) === shown) glass = { backdrop, tone: backdrop ? toneOf(backdrop) : 'dark' };
  }

  function reset() {
    glass = opened = apps = notice = pointed = panel = drives = volume = null;
    query = '';
    results = [];
    origin = null;
    installed = null;
    held = volumeShown = false;
  }

  function release(milliseconds: number) {
    if (!opened || !held) return;
    held = false;
    if (current) choose(current);
    else if (milliseconds > TAP_MS) void api.closeMenu();
  }

  function choose(item: Item) {
    if (!opened) return;
    if (mode === 'apps') return void api.launchApp(item.id);
    const tool = TOOLS.find(({ id }) => id === item.id)!;
    if (tool.id === 'open-app') return void showApps();
    if (tool.id === 'darkroom-settings') return void api.openSettings();
    const { kind, drive } = opened.place;
    const next = panelFor(tool, kind, drive);
    if (!next) return void api.runTool(tool.id, drive ?? undefined);
    pointed = null;
    query = '';
    panel = { kind: next, id: tool.id };
    if (next === 'drives') void api.listDrives().then((list) => (drives = drivesFor(tool.id, list)));
    if (next === 'volume') void setVolume();
  }

  async function showApps() {
    pointed = null;
    query = '';
    const list = await api.appsMenu();
    if (!opened) return;
    apps = list;
    mode = 'apps';
  }

  async function updateResults() {
    const wanted = query;
    if (mode === 'tools') {
      results = search(toolsFor(opened!.place.kind), wanted).slice(0, MAX_RESULTS).map(toItem);
    } else {
      installed ??= api.installedApps();
      const all: Item[] = [...labItems, ...(await installed).map((app) => ({ ...app, icon: null, image: true }))];
      const found = search(all, wanted).slice(0, MAX_RESULTS);
      const entries = await api.appEntries(found.filter(({ icon }) => !icon).map(({ id }) => id));
      // Outra letra chegou enquanto os ícones carregavam.
      if (query !== wanted) return;
      const icons = new Map(entries.map(({ id, icon }) => [id, icon]));
      results = found.map((item) => ({ ...item, icon: item.icon ?? icons.get(item.id) ?? null }));
    }
    pointed = results.length ? { ring: 0, index: 0 } : null;
  }

  async function setVolume(level?: number, muted?: boolean) {
    try {
      volume = await api.volume(level, muted);
    } catch (error) {
      notice = { text: String(error), error: true };
    }
  }

  /** Posição do mouse a partir do centro do disco. */
  const fromCenter = (event: MouseEvent) => ({ x: event.clientX - innerWidth / 2, y: event.clientY - innerHeight / 2 });
  const counts = () => rings.map((ring) => ring.length);

  function onpointermove(event: PointerEvent) {
    if (!opened || panel) return;
    origin ??= { x: event.screenX, y: event.screenY };
    if (!pointed && Math.hypot(event.screenX - origin.x, event.screenY - origin.y) < MOVE) return;
    const { x, y } = fromCenter(event);
    pointed = hit(x, y, mode, counts(), held);
  }

  function onclick(event: MouseEvent) {
    // Enter e espaço num botão também geram clique, sem posição; o próprio botão já respondeu.
    if (!opened || event.detail === 0) return;
    const { x, y } = fromCenter(event);
    if (Math.hypot(x, y) > discRadius(mode)) return void api.closeMenu();
    const spot = panel ? null : hit(x, y, mode, counts(), false);
    if (spot) choose(rings[spot.ring][spot.index]);
  }

  async function onwheel(event: WheelEvent) {
    const { x, y } = fromCenter(event);
    const overCenter = Math.hypot(x, y) < RINGS[mode][0].from;
    if (!opened || (!overCenter && panel?.kind !== 'volume')) return;
    const step = -Math.sign(event.deltaY) * VOLUME_STEP;
    if (!volume) await setVolume();
    if (!volume) return;
    // Guarda já o valor novo: vários giros seguidos não podem partir do mesmo ponto.
    volume = { muted: false, level: Math.min(1, Math.max(0, volume.level + step)) };
    void api.volume(volume.level, false);
    volumeShown = true;
    clearTimeout(volumeTimer);
    volumeTimer = setTimeout(() => (volumeShown = false), 1200);
  }

  function onkeydown(event: KeyboardEvent) {
    if (!opened) return;
    if (event.key === 'Escape') return void api.closeMenu();
    if (panel || held) return;
    if (event.key === 'Enter') {
      if (current) choose(current);
    } else if (event.key === 'Backspace') {
      type(query.slice(0, -1));
    } else if (event.key.startsWith('Arrow') || event.key === 'Tab') {
      move(event.key);
    } else if (event.key.length === 1 && !event.ctrlKey && !event.altKey && !event.metaKey) {
      type((query + event.key).trimStart());
    } else {
      return;
    }
    event.preventDefault();
  }

  function type(text: string) {
    query = text;
    pointed = null;
    if (text) void updateResults();
  }

  /** Esquerda e direita andam no anel; para cima, para baixo e Tab trocam de anel. */
  function move(key: string) {
    const filled = rings.flatMap((ring, index) => (ring.length ? [index] : []));
    if (!filled.length) return;
    if (!pointed) return void (pointed = { ring: filled[0], index: 0 });
    if (key === 'ArrowLeft' || key === 'ArrowRight') {
      const count = rings[pointed.ring].length;
      pointed = { ring: pointed.ring, index: (pointed.index + (key === 'ArrowRight' ? 1 : count - 1)) % count };
      return;
    }
    const ring = filled[(filled.indexOf(pointed.ring) + 1) % filled.length];
    const index = Math.round((pointed.index / rings[pointed.ring].length) * rings[ring].length) % rings[ring].length;
    pointed = { ring, index };
  }

  function pickDrive(letter: string) {
    void api.runTool(panel!.id === 'free-space' ? 'open-drive' : panel!.id, letter);
  }

  const percent = (level: number) => `${Math.round(level * 100)}%`;
  const gigabytes = (bytes: number) => {
    const value = bytes / 1024 ** 3;
    return value >= 1024 ? `${(value / 1024).toFixed(1).replace('.', ',')} TB` : `${Math.round(value)} GB`;
  };

  function offset(index: number, count: number, ring: number) {
    const { x, y } = position(index, count, RINGS[mode][ring].radius);
    return `translate(${x}px, ${y}px)`;
  }

  /** Refaz o vidro quando o disco muda de tamanho. */
  const glassy = (_size: Mode) => (node: HTMLElement) => {
    if (glass?.backdrop) drawGlass(node, glass.backdrop, glass.tone);
  };

  /** Leva o teclado para o painel que abriu. */
  const focus = (node: HTMLElement) => node.focus();

  $effect(() => {
    const listeners = [
      listen<Opened>('menu:open', ({ payload }) => open(payload)),
      listen<number>('menu:release', ({ payload }) => release(payload)),
      listen<{ text: string; error: boolean }>('menu:notice', ({ payload }) => {
        reset();
        notice = payload;
        void loadGlass();
      }),
      listen('menu:close', reset),
    ];
    return () => listeners.forEach((stop) => void stop.then((off) => off()));
  });
</script>

<svelte:window {onpointermove} {onclick} {onwheel} {onkeydown} />

{#if opened && glass}
  <div class={['disc', mode, glass.tone]} {@attach glassy(mode)} style:--radius="{discRadius(mode)}px">
    {#if panel}
      <div class="panel">
        {#if panel.kind === 'confirm'}
          <h1>{CONFIRM[panel.id] ?? `Fechar ${opened.place.name}?`}</h1>
          <p>{panel.id === 'close-program' ? 'O programa pode pedir para salvar.' : 'Salve seu trabalho antes.'}</p>
          <div class="row">
            <button {@attach focus} onclick={() => api.closeMenu()}>Cancelar</button>
            <button class="danger" onclick={() => api.runTool(panel!.id, 'confirmed')}>
              {TOOLS.find(({ id }) => id === panel!.id)!.name}
            </button>
          </div>
        {:else if panel.kind === 'drives'}
          <h1>{TOOLS.find(({ id }) => id === panel!.id)!.name}</h1>
          <div class="drives">
            {#each drives ?? [] as drive (drive.letter)}
              <button onclick={() => pickDrive(drive.letter)}>
                <span class="line"><strong>{drive.letter}</strong> {drive.label}</span>
                {#if drive.total}
                  <small title="Total: {gigabytes(drive.total)}">{gigabytes(drive.free)} livres</small>
                  <span class="bar"><i style:width={percent(1 - drive.free / drive.total)}></i></span>
                {/if}
              </button>
            {:else}
              <p>{drives ? (panel.id === 'eject' ? 'Nenhum pendrive ou CD conectado.' : 'Nenhum disco encontrado.') : 'Lendo os discos…'}</p>
            {/each}
          </div>
        {:else if panel.kind === 'volume'}
          <h1>{volume ? (volume.muted ? 'Sem som' : percent(volume.level)) : 'Volume'}</h1>
          <input
            {@attach focus}
            type="range"
            min="0"
            max="1"
            step="0.01"
            aria-label="Volume"
            value={volume?.level ?? 0}
            oninput={(event) => setVolume(event.currentTarget.valueAsNumber, false)}
          />
          <button onclick={() => setVolume(undefined, !volume?.muted)}>
            <Icon name={volume?.muted ? 'speaker-high' : 'speaker-x'} size={18} />
            {volume?.muted ? 'Ligar o som' : 'Silenciar'}
          </button>
        {:else}
          <h1>Dividir a tela</h1>
          <div class="snaps">
            {#each SNAPS as [id, name] (id)}
              <button class={id} aria-label={name} title={name} onclick={() => api.runTool('snap', id)}><i></i></button>
            {/each}
          </div>
        {/if}
      </div>
    {:else}
      {#each rings as ring, ringIndex (ringIndex)}
        {#each ring as item, index (item.id)}
          <div
            class={['item', { pointed: current === item, dim: item.dim }]}
            style:transform={offset(index, ring.length, ringIndex)}
            role="img"
            aria-label={item.name}
          >
            {#if !item.image}
              <Icon name={item.icon!} size={27} />
            {:else if item.icon}
              <img src={item.icon} alt="" draggable="false" />
            {:else}
              <b>{item.name[0]}</b>
            {/if}
          </div>
        {/each}
      {/each}

      <div class="hub" aria-live="polite">
        {#if volumeShown && volume}
          <Icon name="speaker-high" size={20} />
          <strong>{percent(volume.level)}</strong>
        {:else if query}
          <small class="query">{query}</small>
          <strong class="name">{current?.name ?? 'Nada encontrado'}</strong>
        {:else if current}
          <strong class="name">{current.name}</strong>
        {:else}
          <time>{clock}</time>
          <small>{mode === 'apps' ? 'Aplicativos' : opened.place.name}</small>
        {/if}
      </div>
    {/if}
  </div>
{/if}

{#if notice && glass}
  <div class={['notice', glass.tone, { error: notice.error }]} {@attach !opened && glassy(mode)} role="status">{notice.text}</div>
{/if}

<style>
  .disc,
  .notice {
    isolation: isolate;
    color: var(--text);
    box-shadow: 0 6px 22px rgb(0 0 0 / 28%);
  }

  .light {
    --text: #1d1b1e;
    --muted: #4b474e;
    --line: rgb(0 0 0 / 12%);
    --raised: rgb(255 255 255 / 45%);
    --hover: rgb(255 255 255 / 75%);
    --bubble: rgb(255 255 255 / 70%);
    --shine: rgb(255 255 255 / 95%);
  }

  .disc :global(canvas),
  .notice :global(canvas) {
    position: absolute;
    inset: 0;
    z-index: -1;
    width: 100%;
    height: 100%;
  }

  /* Sem WebGL ou sem a foto da tela. */
  .disc:not(:has(canvas)),
  .notice:not(:has(canvas)) {
    background: rgb(32 30 34 / 94%);
  }

  .disc {
    position: fixed;
    inset: 0;
    margin: auto;
    width: calc(var(--radius) * 2);
    height: calc(var(--radius) * 2);
    border-radius: var(--radius);
    animation: develop 110ms ease-out;
  }

  /* Separa os apps do usuário dos da PugotiLab. */
  .disc.apps::before {
    content: '';
    position: absolute;
    inset: 82px;
    border-radius: 50%;
    border: 1px solid var(--line);
  }

  @keyframes develop {
    from {
      opacity: 0;
      transform: scale(0.94);
    }
  }

  .item {
    position: absolute;
    left: calc(50% - 26px);
    top: calc(50% - 26px);
    width: 52px;
    height: 52px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    transition:
      background 90ms,
      box-shadow 90ms,
      color 90ms;
  }

  .item img {
    width: 34px;
    height: 34px;
  }

  /* Contorno para o ícone branco não sumir no vidro claro. */
  .light .item img {
    filter: drop-shadow(0 0 1px rgb(0 0 0 / 70%));
  }

  .item b {
    font-size: 20px;
    font-weight: 500;
  }

  .dim {
    opacity: 0.45;
  }

  .pointed {
    opacity: 1;
    background: var(--bubble);
    box-shadow:
      inset 0 1px 1px var(--shine),
      inset 0 0 0 1px var(--line),
      0 0 0 1.5px var(--safelight),
      0 0 22px 2px rgb(255 59 47 / 42%);
  }

  .hub {
    position: absolute;
    inset: 0;
    margin: auto;
    width: 138px;
    height: 138px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    text-align: center;
  }

  time {
    font: 300 34px/1.1 'Segoe UI Variable Display', 'Segoe UI', sans-serif;
    font-variant-numeric: tabular-nums;
  }

  small {
    max-width: 100%;
    font-size: 12px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  strong {
    font-weight: 600;
  }

  .hub .name {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
    max-width: 100%;
    font-size: 15px;
    line-height: 1.25;
    overflow-wrap: anywhere;
  }

  .query {
    padding-bottom: 2px;
    color: var(--text);
    border-bottom: 1px solid var(--muted);
  }

  .panel {
    position: absolute;
    inset: 0;
    margin: auto;
    width: 264px;
    height: fit-content;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    text-align: center;
  }

  h1 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  p {
    margin: 0;
    color: var(--muted);
  }

  .row {
    display: flex;
    gap: 8px;
  }

  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 8px 14px;
    border: 1px solid var(--line);
    border-radius: 18px;
    background: var(--raised);
    box-shadow: inset 0 1px 0 var(--line);
  }

  button:hover {
    background: var(--hover);
  }

  .danger {
    border-color: transparent;
    background: #c42b20;
    color: #fff;
  }

  .danger:hover {
    background: #d93528;
  }

  .drives {
    width: 100%;
    max-height: 236px;
    display: grid;
    gap: 6px;
    overflow-y: auto;
  }

  .drives button {
    display: grid;
    grid-template-columns: 1fr auto;
    justify-content: stretch;
    gap: 6px;
    padding: 8px 12px;
    text-align: left;
  }

  .line {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bar {
    grid-column: 1 / -1;
    height: 4px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }

  .bar i {
    display: block;
    height: 100%;
    background: var(--text);
  }

  input[type='range'] {
    width: 200px;
    accent-color: var(--text);
    outline-offset: 6px;
    border-radius: 4px;
  }

  .snaps {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }

  .snaps button {
    position: relative;
    width: 70px;
    height: 46px;
    padding: 0;
    border-radius: 10px;
  }

  .snaps .right {
    grid-column: 3;
  }

  .snaps i {
    position: absolute;
    inset: 5px;
    border-radius: 6px;
    background: var(--muted);
  }

  .snaps button:hover i {
    background: var(--text);
  }

  .snaps :is(.top-left, .left, .bottom-left) i {
    right: 50%;
  }

  .snaps :is(.top-right, .right, .bottom-right) i {
    left: 50%;
  }

  .snaps :is(.top-left, .top, .top-right) i {
    bottom: 50%;
  }

  .snaps :is(.bottom-left, .bottom, .bottom-right) i {
    top: 50%;
  }

  .notice {
    position: fixed;
    inset: 0;
    margin: auto;
    width: fit-content;
    height: fit-content;
    max-width: calc(100% - 8px);
    max-height: 100%;
    padding: 10px 18px;
    border-radius: 21px;
    text-align: center;
    overflow: hidden;
    overflow-wrap: anywhere;
  }

  .notice.error {
    box-shadow: inset 0 0 0 1.5px var(--safelight);
  }

  @media (prefers-reduced-motion: reduce) {
    .disc {
      animation: none;
    }
    .item {
      transition: none;
    }
  }
</style>
