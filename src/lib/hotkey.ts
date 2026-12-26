const MODIFIERS = ['Control', 'Alt', 'AltGraph', 'Shift', 'Meta'];
const NAMES: Record<string, string> = { Control: 'Ctrl', Super: 'Win', Space: 'Espaço' };

type Keys = Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey' | 'getModifierState'>;

/** Texto que o Tauri entende (`Alt+KeyQ`), ou `null` enquanto a combinação não está completa. */
export function fromEvent(event: Keys): string | null {
  if (MODIFIERS.includes(event.key) || !event.code) return null;
  // Em teclados com AltGr (ABNT2, US-Internacional), Ctrl+Alt chega à página só como AltGr.
  const altGr = event.getModifierState('AltGraph');
  const parts = [
    (event.ctrlKey || altGr) && 'Control',
    (event.altKey || altGr) && 'Alt',
    event.shiftKey && 'Shift',
    event.metaKey && 'Super',
  ].filter(Boolean);
  // Uma letra sozinha deixaria de funcionar em todos os programas.
  const alone = parts.length === 0 || (parts.length === 1 && parts[0] === 'Shift');
  if (alone && !/^F\d+$/.test(event.code)) return null;
  return [...parts, event.code].join('+');
}

export function label(hotkey: string): string {
  return hotkey
    .split('+')
    .map((part) => NAMES[part] ?? part.replace(/^(Key|Digit)/, ''))
    .join(' + ');
}
