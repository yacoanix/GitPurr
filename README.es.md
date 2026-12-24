<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-horizontal-dark.svg" />
    <img src="assets/logo-horizontal-light.svg" alt="GitPurr" width="520" />
  </picture>
</p>

<p align="center"><a href="README.md">English</a> · <b>Español</b></p>

# GitPurr

Un cliente de Git de escritorio, libre y gratuito, centrado en un **grafo de commits visual que se maneja con el ratón**. Rápido, ligero y bonito, para **Windows** y **Linux**.

> Estado: beta pública. El uso diario de Git funciona; habrá detalles por pulir hasta la 1.0.

<p align="center">
  <a href="https://github.com/sponsors/yacoanix"><img src="https://img.shields.io/badge/Patrocinar_en_GitHub-bf3989?style=for-the-badge&logo=githubsponsors&logoColor=white" alt="Patrocina GitPurr en GitHub" height="40" /></a>
  &nbsp;
  <a href="https://ko-fi.com/gitpurr"><img src="https://img.shields.io/badge/Donar_en_Ko--fi-d9403d?style=for-the-badge&logo=kofi&logoColor=white" alt="Dona a GitPurr en Ko-fi" height="40" /></a>
</p>

## Instalación

Descarga el instalador más reciente desde [Releases](https://github.com/yacoanix/GitPurr/releases):

- **Windows**: `GitPurr_<versión>_x64-setup.exe`
- **Linux**: `.deb` (Ubuntu/Debian), `.rpm` o `.AppImage`

GitPurr necesita `git` instalado y en el `PATH` (el instalador de Windows ofrece instalarlo con winget; los paquetes `.deb`/`.rpm` dependen de `git`). Las copias instaladas se actualizan solas.

En Windows el instalador pregunta si instalar **solo para ti** (sin permisos de administrador, en `%LOCALAPPDATA%`) o **para todos los usuarios** (`Program Files`, pide permiso de administrador). Si eliges una carpeta en la que no puedes escribir, te lo explica en lugar de fallar, y las actualizaciones de una instalación de administrador piden permiso a Windows cuando hace falta.

## Funciones

- Grafo de commits con carriles de colores, ramas y etiquetas, rápido incluso en repositorios muy grandes
- Clic, doble clic y arrastrar y soltar para el Git de cada día: checkout, merge, rebase, cherry-pick, revert, reset
- Rebase interactivo visual, ediciones rápidas del historial y deshacer
- Preparar cambios por archivo, bloque o línea (marca o arrastra líneas en el margen del diff); commit y amend
- Resolución de conflictos con herramienta de merge integrada
- Fetch / pull / push, fetch automático y stash con un clic
- Diffs (unificado, dividido, archivo completo, por palabras), búsqueda en el historial de archivos, blame y comparación de commits
- Etiquetas, submódulos y worktrees
- Limpieza de ramas: elimina ramas locales ya fusionadas o cuyo upstream se ha borrado
- Cuentas de GitHub, GitLab y Bitbucket: inicia sesión, explora, clona y crea repositorios; lista, crea y haz checkout de pull requests
- Mensajes de commit con IA opcionales, con una herramienta que ya uses (Claude Code, Codex, Gemini CLI, Copilot CLI, Cursor CLI) o un modelo local (Ollama, LM Studio). Sin claves de API; desactivado por defecto
- Usa el `git` de tu sistema: tus claves SSH, gestor de credenciales, hooks y firmas funcionan tal cual
- Tema oscuro y claro, editor de temas, densidad cómoda o compacta
- Interfaz en inglés y en español
- Paleta de comandos (Ctrl+K) para lanzar acciones, cambiar de rama, buscar etiquetas, saltar entre repositorios y abrir ajustes
- Atajos de teclado y pestañas para varios repositorios

## Tecnología

[Tauri 2](https://tauri.app) (Rust) + [Svelte 5](https://svelte.dev) + TypeScript.

## Desarrollo

Requisitos: Rust (estable), Node.js LTS, pnpm, Git y los [requisitos previos de Tauri](https://tauri.app/start/prerequisites/) de tu sistema.

```bash
pnpm install
pnpm tauri dev
```

Los repositorios se pueden abrir desde la línea de comandos: `gitpurr <ruta>` (o `gitpurr .`) abre el repositorio en una pestaña; si GitPurr ya está abierto, la ruta se envía a esa ventana.

Consulta [CONTRIBUTING.md](CONTRIBUTING.md) (en inglés) para el modelo de ramas y las convenciones de commits.

## Licencia

[GPL-3.0](LICENSE)

## Apoya el proyecto

GitPurr es libre y gratuito. Si te ahorra tiempo, puedes apoyar su desarrollo con [GitHub Sponsors](https://github.com/sponsors/yacoanix) o con una donación puntual en [Ko-fi](https://ko-fi.com/gitpurr).

<p align="center">
  <a href="https://github.com/sponsors/yacoanix"><img src="https://img.shields.io/badge/Patrocinar_en_GitHub-bf3989?style=for-the-badge&logo=githubsponsors&logoColor=white" alt="Patrocina GitPurr en GitHub" height="40" /></a>
  &nbsp;
  <a href="https://ko-fi.com/gitpurr"><img src="https://img.shields.io/badge/Donar_en_Ko--fi-d9403d?style=for-the-badge&logo=kofi&logoColor=white" alt="Dona a GitPurr en Ko-fi" height="40" /></a>
</p>
