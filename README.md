# Parkimo

![Parkimo, étude de capacité de stationnement](docs/banniere.png)

**[Ouvrir l'application · Open the app](https://ninjathune-human.github.io/parkimo/)**

## Français

**Pitch.** Étude de capacité de stationnement en temps réel, dans l'esprit de TestFit, adaptée aux règles françaises : on dessine une parcelle, on glisse une poignée, le plan se recalcule en quelques millisecondes (places, allées, PMR, IRVE, plantations, circulation, estimation).

**Principes.**
- Moteur en Rust compilé en WebAssembly, interface en un seul fichier `index.html` : rien à installer, PC, iPad et iPhone, tactile et stylet.
- Un pipeline unique, rejoué à chaque geste : reculs, obstacles, places en bordure, rangées au cœur optimisées, îlots plantés, accès et circulation.
- Normes françaises (NF P 91-100, NF P 91-120), places droites ou en épis (Neufert), fond de carte et cadastre IGN, exports DXF et tableur.
- Les calculs restent dans le navigateur.

**Pour aller plus loin.** [Documentation technique](docs/documentation.md) · [Charte des principes](docs/2026-11-13-charte-des-principes.md)

**Licences.** Aucun fichier de licence n'est encore publié pour le code de Parkimo. Dépendances Rust : `geo`, `serde`, `serde_json` et leurs sous-dépendances, sous licences MIT ou Apache-2.0. Fond de carte et cadastre : données de l'IGN (Géoplateforme), selon les conditions de l'IGN.

## English

**Pitch.** Real-time parking capacity study in the spirit of TestFit, tuned for French rules: draw a plot, drag a handle, and the plan is recomputed in milliseconds (stalls, aisles, accessible bays, EV charging, planting, traffic flow, cost estimate).

**Principles.**
- Rust engine compiled to WebAssembly, interface in a single `index.html`: nothing to install, works on PC, iPad and iPhone, touch and stylus.
- One pipeline replayed on every gesture: setbacks, obstacles, perimeter stalls, optimised inner rows, planted islands, access and circulation.
- French standards (NF P 91-100, NF P 91-120), perpendicular or angled stalls (Neufert), IGN basemap and cadastre, DXF and spreadsheet export.
- All computation stays in the browser.

**Learn more.** [Technical documentation](docs/documentation.md) (in French) · [Principles charter](docs/2026-11-13-charte-des-principes.md) (in French)

**Licences.** No licence file has been published yet for Parkimo's own code. Rust dependencies: `geo`, `serde`, `serde_json` and their sub-dependencies, under MIT or Apache-2.0. Basemap and cadastre: IGN data (Géoplateforme), under IGN's terms.
