<p align="center"><img src="assets/SpyMesh_brand_assets/spymesh-banner-800x500.png" alt="SpyMesh — visualizador 3D leve" width="560"></p>

# SpyMesh

Visualizador 3D simples para **STL, 3MF e OBJ**, no estilo do Quick Look do macOS:
abre o arquivo e mostra o modelo para você girar, dar zoom e mover. Só isso.

Feito em Rust puro (egui + OpenGL), roda em macOS, Windows e Linux.

## Como usar

- **Abrir**: arraste o arquivo para a janela, use `⌘O` / `Ctrl+O`, ou "Abrir com…" no Finder.
- **Girar**: arrastar com o botão esquerdo.
- **Zoom**: roda do mouse ou pinça no trackpad.
- **Mover**: arrastar com o botão direito (ou Shift + arrastar).
- **Reenquadrar**: duplo clique.

A janela segue o modo claro/escuro do sistema (`SPYMESH_THEME=light` ou `dark` força um deles).

## Miniaturas no explorador de arquivos

O SpyMesh também mostra a miniatura 3D direto no gerenciador de arquivos, sem abrir o app:

| Sistema | Formatos | Como é instalado |
|---|---|---|
| macOS (Finder) | 3MF, OBJ¹ | Extensão dentro do app; vale depois de abrir o SpyMesh uma vez |
| Windows (Explorer) | STL, OBJ, 3MF | O SpyMesh.exe registra para o seu usuário ao ser aberto (sem admin) |
| Linux (Nautilus, Nemo, Thunar…) | STL, OBJ, 3MF | O pacote `.deb` instala o thumbnailer |

¹ No macOS, STL e OBJ já têm miniatura do próprio sistema, que tem prioridade.

No macOS, os **.3mf** também ganham pré-visualização 3D interativa no **Quick Look** (barra de
espaço) e na **visualização em galeria** do Finder, com os mesmos controles do app (a roda de
qualquer mouse dá zoom, sem precisar de Option/Alt).

Se as miniaturas antigas continuarem aparecendo, limpe o cache:
- macOS: `qlmanage -r cache && killall Finder`
- Windows: Limpeza de Disco → "Miniaturas"
- Linux: `rm -rf ~/.cache/thumbnails`

Para remover o registro no Windows: `spymesh.exe --unregister-thumbnails`.

Para gerar uma miniatura pela linha de comando:

```bash
spymesh --thumbnail modelo.3mf miniatura.png 512
```

## Baixar

Os instaladores ficam na página de [Releases](../../releases).

> No macOS o app ainda não é assinado: na primeira vez, clique com o botão direito
> no SpyMesh → **Abrir** → **Abrir**.

## Compilar

Requer [Rust](https://rustup.rs).

```bash
cargo run --release -- caminho/do/modelo.stl
```

Para gerar o `.app`/`.dmg` no macOS (já com a extensão de miniaturas):

```bash
cargo install cargo-packager --locked
scripts/package-macos.sh
```

No Windows/Linux:

```bash
cargo build --release
cargo packager --release
```

No Linux, instale antes: `libgtk-3-dev libxkbcommon-dev libgl1-mesa-dev libwayland-dev`.

## Publicar uma versão

Crie uma tag `vX.Y.Z` e envie (`git push --tags`). O GitHub Actions compila
para macOS (Apple Silicon e Intel), Windows e Linux e anexa os arquivos ao release.

## Licença

MIT

## Marca

A logo fica em [`assets/SpyMesh_brand_assets`](assets/SpyMesh_brand_assets) (SVG e PNG). Os ícones de cada
sistema (`assets/icon.icns`, `assets/icon.ico`, `assets/icon-*.png`) e as imagens do instalador do Windows
(`assets/installer/`) são gerados a partir de `spymesh-icon.svg`.
