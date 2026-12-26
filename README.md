# Darkroom

Menu circular de atalhos para Windows 11, aberto no cursor.

- **Alt+Q:** ferramentas do Windows, conforme a janela embaixo do cursor (área de trabalho, pasta, Este Computador ou outro programa).
- **Alt+P:** apps fixados e mais usados no anel de dentro, apps da PugotiLab no de fora.

Segurar, apontar e soltar executa. Um toque deixa o menu aberto para clicar. A roda do mouse no centro muda o volume, digitar busca e Esc fecha. Os ajustes abrem pelo ícone na bandeja ou abrindo o app de novo.

A contagem de uso e as preferências ficam só no PC, em `%APPDATA%\com.pugotilab.darkroom`.

## Desenvolvimento

Tauri 2, Svelte 5 e Rust. Só Windows.

```sh
npm install
npm run check && npm test && npm run build && npm run test:rust
# Cópia de teste, com dados separados da instalada:
npx tauri build --debug --no-bundle --config '{"identifier":"com.pugotilab.darkroom.teste"}'
# Instalador em src-tauri/target/release/bundle/nsis:
npx tauri build
```

| Onde | O quê |
|---|---|
| `src/lib/actions.ts` | nome, ícone e lugares de cada atalho, e os menus padrão |
| `src-tauri/src/actions.rs` | o que cada atalho faz, pelo mesmo id |
| `src-tauri/src/place.rs` | em que lugar o menu foi aberto |
| `src-tauri/src/menu.rs` | janela, foco e tecla segurada |
| `src/lib/glass.ts`, `src-tauri/src/backdrop.rs` | vidro do menu e a foto do que está atrás dele |
| `src-tauri/src/apps.rs`, `usage.rs` | apps do menu Iniciar, da PugotiLab e contagem de uso |

O menu abre com uma foto do pedaço da tela atrás dele, guardada só na memória enquanto ele aparece, e o vidro a refrata. A janela de ajustes usa o acrílico do Windows.

Ícones: [Phosphor](https://phosphoricons.com) (MIT). Vidro: adaptado de [liquid-glass](https://github.com/archisvaze/liquid-glass), de Archis Vaze (MIT, ver `LICENSES/liquid-glass.txt`).
