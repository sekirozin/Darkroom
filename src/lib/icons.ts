// Ícones Phosphor (MIT). O `glob` precisa da lista escrita aqui, para o pacote inteiro não entrar no app.
const files = import.meta.glob<string>(
  [
    '/node_modules/@phosphor-icons/core/assets/light/{app-window,arrow-clockwise,arrow-down,arrow-up,arrows-clockwise,bluetooth,broom,calculator,camera,chart-pie-slice,columns,copy,cpu,dots-six-vertical,eject,eye,eye-slash,file-plus,file-zip,folder-open,folder-plus,gauge,gear-six,hard-drives,info,keyboard,lock-simple,magnifying-glass,minus,monitor,notepad,package,pencil-simple,plus,power,pulse,push-pin,sliders-horizontal,speaker-hifi,speaker-high,speaker-x,squares-four,terminal-window,toolbox,trash,wifi-high,x}-light.svg',
  ],
  { query: '?raw', import: 'default', eager: true },
);

export const icons: Record<string, string> = Object.fromEntries(
  Object.entries(files).map(([path, svg]) => [path.match(/([^/]+)-light\.svg$/)![1], svg]),
);

const labFiles = import.meta.glob<string>('/src/assets/pugotilab/*.svg', { query: '?url', import: 'default', eager: true });

/** Ícone de um app da PugotiLab pelo id do backend (`lab:kraken`). */
export function labIcon(id: string): string {
  return labFiles[`/src/assets/pugotilab/icon-${id.replace('lab:', '')}-color.svg`];
}
