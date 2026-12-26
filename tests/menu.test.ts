import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { DEFAULTS, MAX_TOOLS, PLACES, TOOLS, drivesFor, menuFor, panelFor, toolsFor } from '../src/lib/actions.ts';
import { parseBackdrop, toneOf } from '../src/lib/glass.ts';
import { fromEvent, label } from '../src/lib/hotkey.ts';
import { RINGS, discRadius, hit, position } from '../src/lib/ring.ts';
import { search } from '../src/lib/search.ts';

const tool = (id: string) => TOOLS.find((t) => t.id === id)!;

test('apontar para um ícone escolhe esse ícone', () => {
  for (const mode of ['tools', 'apps'] as const) {
    const counts = [10, 11];
    RINGS[mode].forEach(({ radius }, ring) => {
      for (let index = 0; index < counts[ring]; index++) {
        const { x, y } = position(index, counts[ring], radius);
        assert.deepEqual(hit(x, y, mode, counts, false), { ring, index });
      }
    });
  }
});

test('o centro não escolhe nada e passar do disco só vale com a tecla segurada', () => {
  assert.equal(hit(10, 10, 'tools', [8], true), null);
  const far = -(discRadius('tools') + 40);
  assert.equal(hit(0, far, 'tools', [8], false), null);
  assert.deepEqual(hit(0, far, 'tools', [8], true), { ring: 0, index: 0 });
  assert.deepEqual(hit(0, -270, 'apps', [6, 0], true), { ring: 0, index: 0 });
  assert.equal(hit(0, -120, 'apps', [0, 11], false), null);
});

test('os menus padrão só usam atalhos que existem naquele lugar', () => {
  for (const { id } of PLACES) {
    assert.deepEqual(menuFor(id).map((t) => t.id), DEFAULTS[id]);
    assert.ok(DEFAULTS[id].length <= MAX_TOOLS);
  }
});

test('o menu respeita a ordem do usuário e ignora o que não existe', () => {
  assert.deepEqual(menuFor('folder', ['rename', 'sumiu', 'shutdown']).map((t) => t.id), ['rename', 'shutdown']);
  assert.deepEqual(menuFor('folder', []), []);
  assert.equal(toolsFor('drives').some((t) => t.id === 'new-folder'), false);
});

test('todo atalho tem execução no Windows e ícone no app', () => {
  const rust = readFileSync(new URL('../src-tauri/src/actions.rs', import.meta.url), 'utf8');
  const icons = readFileSync(new URL('../src/lib/icons.ts', import.meta.url), 'utf8');
  const onlyInPage = ['open-app', 'volume', 'free-space', 'darkroom-settings'];
  assert.equal(new Set(TOOLS.map((t) => t.id)).size, TOOLS.length);
  for (const { id, icon } of TOOLS) {
    assert.ok(onlyInPage.includes(id) || rust.includes(`"${id}"`), `${id} sem execução`);
    assert.match(icons, new RegExp(`[{,]${icon}[,}]`), `${icon} sem ícone`);
  }
});

test('desligar, reiniciar e fechar programa sempre pedem confirmação', () => {
  for (const id of ['shutdown', 'restart', 'close-program']) {
    assert.equal(panelFor(tool(id), 'program', null), 'confirm');
  }
});

test('ações de disco só perguntam qual quando nenhum está selecionado', () => {
  assert.equal(panelFor(tool('eject'), 'drives', null), 'drives');
  assert.equal(panelFor(tool('eject'), 'drives', 'E:'), null);
  assert.equal(panelFor(tool('free-space'), 'drives', 'E:'), 'drives');
  assert.equal(panelFor(tool('properties'), 'drives', null), 'drives');
  assert.equal(panelFor(tool('properties'), 'folder', null), null);
});

test('PQA-780: ejetar só oferece removíveis e limpar só discos do computador', () => {
  const drives = ['local', 'removable', 'network'].map((kind) => ({ kind }));
  assert.deepEqual(drivesFor('eject', drives), [{ kind: 'removable' }]);
  assert.deepEqual(drivesFor('clean-disk', drives), [{ kind: 'local' }]);
  assert.equal(drivesFor('free-space', drives).length, 3);
});

test('a busca ignora acento e põe na frente quem começa com o texto', () => {
  const items = ['Google Chrome', 'Área de trabalho', 'Chrome', 'Synchro'].map((name) => ({ name }));
  assert.deepEqual(search(items, 'chro').map((i) => i.name), ['Chrome', 'Google Chrome', 'Synchro']);
  assert.deepEqual(search(items, 'area').map((i) => i.name), ['Área de trabalho']);
});

test('PQA-779: gravar atalho exige modificador, aceita AltGr e mostra um nome legível', () => {
  const keys = { key: 'q', code: 'KeyQ', ctrlKey: false, altKey: true, shiftKey: false, metaKey: false, getModifierState: () => false };
  assert.equal(fromEvent(keys), 'Alt+KeyQ');
  assert.equal(fromEvent({ ...keys, altKey: false }), null);
  assert.equal(fromEvent({ ...keys, altKey: false, shiftKey: true }), null);
  assert.equal(fromEvent({ ...keys, key: 'Alt', code: 'AltLeft' }), null);
  assert.equal(fromEvent({ ...keys, altKey: false, key: 'F9', code: 'F9' }), 'F9');
  const altGr = (name: string) => name === 'AltGraph';
  assert.equal(fromEvent({ ...keys, key: 'µ', code: 'KeyM', altKey: false, getModifierState: altGr }), 'Control+Alt+KeyM');
  assert.equal(label('Control+Alt+Digit1'), 'Ctrl + Alt + 1');
});

test('PQA-781: o vidro fica claro sobre fundo claro e escuro sobre fundo escuro', () => {
  const photo = (...bgr: number[]) => {
    const data = new Uint8Array(8 + 16 * 16 * 4);
    new Uint32Array(data.buffer, 0, 2).fill(16);
    for (let at = 8; at < data.length; at += 4) data.set(bgr, at);
    return parseBackdrop(data.buffer)!;
  };
  assert.equal(photo(1, 2, 3).width, 16);
  assert.equal(photo(1, 2, 3).pixels.length, 16 * 16 * 4);
  assert.equal(toneOf(photo(255, 255, 255)), 'light');
  assert.equal(toneOf(photo(30, 30, 30)), 'dark');
  assert.equal(toneOf(photo(255, 0, 0)), 'dark');
  assert.equal(parseBackdrop(new ArrayBuffer(0)), null);
});
