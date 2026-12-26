// Ferramentas do Alt+Q. O que cada uma faz está em `src-tauri/src/actions.rs`, pelo mesmo id.

export type Place = 'desktop' | 'folder' | 'drives' | 'program';

/** Antes de executar, o menu pede algo ao usuário. */
export type Panel = 'confirm' | 'drives' | 'volume' | 'snap';

export interface Tool {
  id: string;
  name: string;
  icon: string;
  /** Lugares em que funciona; ausente vale para todos. */
  places?: Place[];
  panel?: Panel;
}

export const PLACES: { id: Place; name: string }[] = [
  { id: 'desktop', name: 'Área de trabalho' },
  { id: 'folder', name: 'Pasta' },
  { id: 'drives', name: 'Este Computador' },
  { id: 'program', name: 'Outros programas' },
];

const FILES: Place[] = ['desktop', 'folder'];

export const TOOLS: Tool[] = [
  { id: 'new-folder', name: 'Nova pasta', icon: 'folder-plus', places: FILES },
  { id: 'new-text-file', name: 'Novo arquivo de texto', icon: 'file-plus', places: FILES },
  { id: 'terminal-here', name: 'Abrir terminal aqui', icon: 'terminal-window', places: FILES },
  { id: 'copy-path', name: 'Copiar caminho', icon: 'copy', places: FILES },
  { id: 'compress', name: 'Compactar', icon: 'file-zip', places: FILES },
  { id: 'rename', name: 'Renomear', icon: 'pencil-simple', places: FILES },
  { id: 'hidden-files', name: 'Arquivos ocultos', icon: 'eye', places: FILES },
  { id: 'properties', name: 'Propriedades', icon: 'info', places: ['desktop', 'folder', 'drives'] },
  { id: 'desktop-icons', name: 'Mostrar ou ocultar ícones', icon: 'squares-four', places: ['desktop'] },

  { id: 'free-space', name: 'Espaço livre', icon: 'chart-pie-slice', panel: 'drives' },
  { id: 'clean-disk', name: 'Limpar disco', icon: 'broom', panel: 'drives' },
  { id: 'eject', name: 'Ejetar', icon: 'eject', panel: 'drives' },
  { id: 'optimize', name: 'Otimizar discos', icon: 'gauge' },
  { id: 'disk-management', name: 'Gerenciar discos', icon: 'hard-drives' },

  { id: 'snap', name: 'Dividir a tela', icon: 'columns', places: ['program', 'folder', 'drives'], panel: 'snap' },
  { id: 'pin-top', name: 'Fixar no topo', icon: 'push-pin', places: ['program', 'folder', 'drives'] },
  { id: 'minimize', name: 'Minimizar', icon: 'minus', places: ['program', 'folder', 'drives'] },
  { id: 'close-program', name: 'Fechar programa', icon: 'x', places: ['program'], panel: 'confirm' },

  { id: 'open-app', name: 'Abrir app', icon: 'app-window' },
  { id: 'screenshot', name: 'Capturar tela', icon: 'camera' },
  { id: 'volume', name: 'Volume', icon: 'speaker-high', panel: 'volume' },
  { id: 'settings', name: 'Configurações', icon: 'gear-six' },
  { id: 'task-manager', name: 'Gerenciador de Tarefas', icon: 'pulse' },
  { id: 'recycle-bin', name: 'Lixeira', icon: 'trash' },
  { id: 'explorer', name: 'Explorador de Arquivos', icon: 'folder-open' },
  { id: 'calculator', name: 'Calculadora', icon: 'calculator' },
  { id: 'notepad', name: 'Bloco de Notas', icon: 'notepad' },
  { id: 'network', name: 'Rede e Internet', icon: 'wifi-high' },
  { id: 'bluetooth', name: 'Bluetooth', icon: 'bluetooth' },
  { id: 'sound', name: 'Som', icon: 'speaker-hifi' },
  { id: 'display', name: 'Tela', icon: 'monitor' },
  { id: 'installed-apps', name: 'Aplicativos instalados', icon: 'package' },
  { id: 'windows-update', name: 'Windows Update', icon: 'arrows-clockwise' },
  { id: 'control-panel', name: 'Painel de Controle', icon: 'sliders-horizontal' },
  { id: 'device-manager', name: 'Gerenciador de Dispositivos', icon: 'cpu' },
  { id: 'lock', name: 'Bloquear', icon: 'lock-simple' },
  { id: 'shutdown', name: 'Desligar', icon: 'power', panel: 'confirm' },
  { id: 'restart', name: 'Reiniciar', icon: 'arrow-clockwise', panel: 'confirm' },
  { id: 'darkroom-settings', name: 'Ajustes do Darkroom', icon: 'toolbox' },
];

export const MAX_TOOLS = 12;

export const DEFAULTS: Record<Place, string[]> = {
  desktop: [
    'new-folder', 'open-app', 'screenshot', 'settings', 'task-manager',
    'recycle-bin', 'desktop-icons', 'lock', 'shutdown', 'restart',
  ],
  folder: [
    'new-folder', 'new-text-file', 'terminal-here', 'copy-path',
    'compress', 'rename', 'hidden-files', 'properties',
  ],
  drives: ['free-space', 'clean-disk', 'optimize', 'disk-management', 'eject', 'properties'],
  program: ['screenshot', 'volume', 'pin-top', 'snap', 'close-program'],
};

export function toolsFor(place: Place): Tool[] {
  return TOOLS.filter((tool) => !tool.places || tool.places.includes(place));
}

/** Atalhos do lugar, na ordem do usuário. Um id que não existe mais é ignorado. */
export function menuFor(place: Place, chosen?: string[] | null): Tool[] {
  const available = toolsFor(place);
  return (chosen ?? DEFAULTS[place])
    .flatMap((id) => available.find((tool) => tool.id === id) ?? [])
    .slice(0, MAX_TOOLS);
}

/** Discos em que a ferramenta faz sentido. */
export function drivesFor<T extends { kind: string }>(id: string, drives: T[]): T[] {
  if (id === 'eject') return drives.filter(({ kind }) => kind === 'removable');
  if (id === 'clean-disk') return drives.filter(({ kind }) => kind === 'local');
  return drives;
}

/** O que falta perguntar antes de executar, se faltar algo. */
export function panelFor(tool: Tool, place: Place, drive: string | null): Panel | null {
  if (tool.id === 'free-space') return 'drives';
  const wantsDrive = tool.panel === 'drives' || (tool.id === 'properties' && place === 'drives');
  if (wantsDrive) return drive ? null : 'drives';
  return tool.panel ?? null;
}
